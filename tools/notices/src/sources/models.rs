use std::{collections::BTreeSet, path::Path};

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use speclint::{Level, Profile};

use super::{REPO, toml::relative};

use crate::{
    model::{Component, Inventory, Scope},
    policy,
};

pub fn collect(
    root: &Path,
    fixture: bool,
    lock: Option<&Path>,
    inventory: &mut Inventory,
) -> Result<()> {
    let default_lock = root.join(if fixture {
        "models.lock.json"
    } else {
        "models/models.lock.json"
    });
    let lock = lock.unwrap_or(&default_lock);
    let model_docs = root.join("models/LICENSES");
    let schema = Path::new(REPO).join("models/models.lock.schema.json");
    let doc: Value = super::json(lock)?;
    // Use the same implementation as `speclint models --profile release`.
    let (diagnostics, manifest) = speclint::models(lock, &schema, &model_docs, Profile::Release);
    let passed = !speclint::has_errors(&diagnostics);
    for diagnostic in diagnostics
        .into_iter()
        .filter(|diag| diag.level == Level::Error)
    {
        inventory.reject(&diagnostic.code, diagnostic.message);
    }
    if passed {
        for (index, value) in doc["models"].as_array().into_iter().flatten().enumerate() {
            if !manifest
                .resources
                .iter()
                .any(|resource| value["id"] == resource.id && value["version"] == resource.version)
            {
                continue;
            }
            let name = value["id"].as_str().unwrap_or_default();
            if doc["models"]
                .as_array()
                .is_some_and(|entries| entries[..index].iter().any(|entry| entry["id"] == name))
            {
                inventory.reject(name, "duplicate model id");
                continue;
            }
            match normalize(&model_docs, name, value) {
                Ok(component) => inventory.add(component),
                Err(error) => inventory.reject(name, error),
            }
        }
    }
    Ok(())
}

fn normalize(docs: &Path, name: &str, value: &Value) -> Result<Component> {
    ensure!(
        value["commercial"] != "no",
        "model does not permit commercial use"
    );
    let layer = &value["licenses"];
    for kind in ["code", "weights", "dataset"] {
        let id = layer[kind]["id"].as_str();
        let expression = policy::expression(id)?;
        ensure!(
            layer[kind]["commercial_ok"] != "no"
                && expression.evaluate(|req| { !req.license.to_string().starts_with("CC-BY-NC-") }),
            "{kind} license {expression} does not permit commercial use"
        );
    }
    let mut notices = BTreeSet::new();
    for file in value["notice_files"].as_array().into_iter().flatten() {
        let path = file.as_str().unwrap_or_default();
        ensure!(relative(path), "invalid notice path {path}");
        let text = super::read(&docs.join(name).join(path))?;
        if !text.trim().is_empty() {
            notices.insert(text);
        }
    }
    ensure!(!notices.is_empty(), "missing model license text");
    let files = value["files"].as_array().cloned().unwrap_or_default();
    for file in &files {
        ensure!(
            relative(file["name"].as_str().unwrap_or_default()),
            "invalid model file path"
        );
    }
    let version = value["version"].as_str().unwrap_or_default();
    // Keep metadata the CycloneDX and notices adapters need, without local evidence paths.
    Ok(Component {
        name: name.to_owned(),
        version: version.to_owned(),
        purl: Some(format!("pkg:generic/{name}@{version}")),
        kind: "model".to_owned(),
        scope: Scope::Required,
        licenses: layer["weights"]["id"].as_str().map(str::to_owned),
        source_url: value["source"]["url"].as_str().map(str::to_owned),
        shipped_files: files.into_iter().map(|file| json!({
            "name": file["name"], "sha256": file["sha256"], "size": file["size"],
            "bundled": file["bundled"].as_bool().unwrap_or(false), "url_path": file["url_path"],
        })).collect(),
        license_texts: [(name.to_owned(), notices)].into(),
        model: Some(json!({
            "code": layer["code"]["id"], "weights": layer["weights"]["id"], "dataset": layer["dataset"]["id"],
            "verdict": value["verdict"], "revoked": value["revoked"].as_bool().unwrap_or(false), "attribution": value["attribution"],
        })),
        ..Component::default()
    })
}
