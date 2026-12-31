use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use anyhow::{Context, Result, anyhow, ensure};
use serde_json::Value;

use super::read;
use crate::{
    model::{Component, Inventory, Scope},
    policy,
};

const SCHEMA: &str = include_str!(
    "../../../../specs/features/SPEC-D07-notices-sbom/contracts/third-party.schema.json"
);
const DENIED: &[&str] = &[
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
    "SSPL-1.0",
    "CC-BY-NC-4.0",
    "CC-BY-NC-SA-4.0",
];

pub type Overrides = BTreeMap<String, String>;

pub fn collect(path: &Path, inventory: &mut Inventory) -> Result<Overrides> {
    let root = path
        .parent()
        .ok_or_else(|| anyhow!("manifest needs a parent directory"))?;
    let manifest: Value = toml::from_str(&read(path)?).context("parse THIRD_PARTY.toml")?;
    let schema = serde_json::from_str(SCHEMA)?;
    let validator = jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&schema)?;
    let mut invalid = BTreeSet::new();
    for error in validator.iter_errors(&manifest) {
        let instance = error.instance_path().to_string();
        let index = instance
            .strip_prefix("/component/")
            .and_then(|rest| rest.split('/').next())
            .and_then(|index| index.parse::<usize>().ok());
        if let Some(index) = index {
            if invalid.insert(index) {
                let name = manifest["component"][index]["name"]
                    .as_str()
                    .unwrap_or("THIRD_PARTY.toml component");
                inventory.reject(name, error);
            }
        } else {
            inventory.reject("THIRD_PARTY.toml", error);
            return Ok(Overrides::new());
        }
    }

    let allow = strings(&manifest["policy"]["allow"]);
    let deny = strings(&manifest["policy"]["deny"]);
    if let Some(components) = manifest["component"].as_array() {
        for (index, component) in components.iter().enumerate() {
            if invalid.contains(&index) {
                continue;
            }
            let name = component["name"].as_str().unwrap_or_default();
            match normalize(root, component, |id| {
                allow.contains(id) && !deny.contains(id) && !DENIED.contains(&id)
            }) {
                Ok(component) => inventory.add(component),
                Err(error) => inventory.reject(name, error),
            }
        }
    }
    let mut overrides = Overrides::new();
    for entry in manifest["override"].as_array().into_iter().flatten() {
        let purl = entry["purl"].as_str().unwrap_or_default();
        let spdx = entry["spdx"].as_str().unwrap_or_default();
        let valid = ["reason", "approved_by"].iter().all(|field| {
            entry[field]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
        });
        if !valid || policy::expression(Some(spdx)).is_err() || overrides.contains_key(purl) {
            inventory.reject(purl, "invalid or duplicate license override");
        } else {
            overrides.insert(purl.to_owned(), spdx.to_owned());
        }
    }
    Ok(overrides)
}

fn strings(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

pub fn relative(value: &str) -> bool {
    !value.contains(['\\', ':'])
        && value
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn normalize(root: &Path, value: &Value, allowed: impl Fn(&str) -> bool) -> Result<Component> {
    let files = value["files"].as_array().cloned().unwrap_or_default();
    let kind = value["kind"].as_str().unwrap_or_default();
    for file in &files {
        let path = file["path"].as_str().unwrap_or_default();
        ensure!(relative(path), "invalid bundle path {path}");
        let vendor_binary = ["dll", "exe", "node", "lib", "sys", "ocx", "msi"]
            .iter()
            .any(|extension| {
                Path::new(path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            });
        if vendor_binary
            || matches!(kind, "native-dll" | "redistributable")
            || !file["hash_source"].is_null()
            || !file["sha256"].is_null()
        {
            ensure!(
                !path.contains(['*', '?', '[', ']']),
                "binary file {path} needs an exact path"
            );
            ensure!(
                !file["sha256"].is_null() || !file["hash_source"].is_null(),
                "binary file {path} needs sha256 or signed-stage"
            );
            ensure!(
                file["hash_source"].is_null()
                    || Path::new(path)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("dll")),
                "{path}: signed-stage is reserved for project DLLs"
            );
        }
    }
    let source_offer = value["source_offer"].as_str();
    ensure!(
        source_offer.is_none_or(relative),
        "invalid source offer path"
    );
    let license = value["spdx"].as_str();
    let expression = policy::select(license, &allowed, None)?;
    let chosen = value["chosen"].as_str();
    let branch = policy::select(chosen.or(license), allowed, None)?;
    let branch_ids: BTreeSet<_> = branch
        .requirements()
        .map(|req| req.req.to_string())
        .collect();
    let all_ids: BTreeSet<_> = expression
        .requirements()
        .map(|req| req.req.to_string())
        .collect();
    ensure!(
        branch_ids.is_subset(&all_ids)
            && expression.evaluate(|req| branch_ids.contains(&req.to_string())),
        "chosen license does not satisfy {expression}"
    );
    ensure!(
        !branch.iter().any(|node| matches!(
            node,
            spdx::expression::ExprNode::Op(spdx::expression::Operator::Or)
        )),
        "choose a license branch for {expression}"
    );
    let mut license_texts = BTreeMap::new();
    for id in branch_ids {
        let text = read(&root.join("licenses").join(format!("{id}.txt")))
            .with_context(|| format!("missing license text for {id}"))?;
        ensure!(!text.trim().is_empty(), "missing license text for {id}");
        license_texts.insert(id, BTreeSet::from([text]));
    }

    Ok(Component {
        name: value["name"].as_str().unwrap_or_default().to_owned(),
        version: value["version"].as_str().unwrap_or_default().to_owned(),
        kind: kind.to_owned(),
        purl: value["purl"].as_str().map(str::to_owned),
        licenses: license.map(str::to_owned),
        copyright: value["copyright"].as_str().map(str::to_owned),
        source_url: value["source_url"].as_str().map(str::to_owned),
        chosen: chosen.map(str::to_owned),
        source_offer: source_offer.map(str::to_owned),
        shipped_files: files,
        obligations: strings(&value["obligations"]),
        license_texts,
        scope: Scope::Required,
        ..Component::default()
    })
}
