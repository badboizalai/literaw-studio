//! CycloneDX 1.6 SBOM following contracts/sbom-profile.md, validated offline.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::model::{Component, Inventory, Scope};

const SUMS: &str = include_str!("../schema/SHA256SUMS");
const SCHEMAS: [(&str, &str); 3] = [
    (
        "bom-1.6.schema.json",
        include_str!("../schema/bom-1.6.schema.json"),
    ),
    (
        "spdx.schema.json",
        include_str!("../schema/spdx.schema.json"),
    ),
    (
        "jsf-0.82.schema.json",
        include_str!("../schema/jsf-0.82.schema.json"),
    ),
];
const SCHEMA_BASE: &str = "http://cyclonedx.org/schema/";
const TOOLCHAIN: &str = include_str!("../../../rust-toolchain.toml");
const PACKAGE: &str = include_str!("../../../package.json");
const CARGO_ABOUT: &str = "0.9.3";

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn hash_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Ok(sha256(&bytes))
}

fn hashes(digest: &str) -> Value {
    json!([{ "alg": "SHA-256", "content": digest }])
}

fn file_component(parent: &str, name: &str, digest: &str) -> Value {
    json!({
        "type": "file",
        "bom-ref": format!("{parent}#{name}"),
        "name": name,
        "hashes": hashes(digest),
    })
}

fn walk(root: &Path, prefix: &str, out: &mut BTreeMap<String, String>) -> Result<()> {
    for entry in fs::read_dir(root.join(prefix))? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().context("payload file name is not UTF-8")?;
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if entry.file_type()?.is_dir() {
            walk(root, &path, out)?;
        } else {
            out.insert(path, hash_file(&entry.path())?);
        }
    }
    Ok(())
}

/// Hashes of one component's files: from the final payload if given, else from pins.
fn files(component: &Component, reference: &str, payload: Option<&Path>) -> Result<Vec<Value>> {
    let mut digests = BTreeMap::new();
    let mut lazy = BTreeSet::new();
    for file in &component.shipped_files {
        if component.model.is_some() {
            let name = file["name"].as_str().unwrap_or_default();
            if let Some(digest) = file["sha256"].as_str() {
                digests.insert(name.to_owned(), digest.to_owned());
            }
            if file["bundled"] == false {
                lazy.insert(name.to_owned());
            }
            continue;
        }
        let path = file["path"].as_str().unwrap_or_default();
        // An all-zero digest is a pin still to be made, not a hash.
        let pin = file["sha256"]
            .as_str()
            .filter(|digest| digest.bytes().any(|byte| byte != b'0'));
        let Some(payload) = payload else {
            if let Some(pin) = pin {
                digests.insert(path.to_owned(), pin.to_owned());
            }
            continue;
        };
        if let Some(glob) = path.find(['*', '?', '[']) {
            let prefix = path[..glob].rfind('/').map_or("", |end| &path[..end]);
            if payload.join(prefix).is_dir() {
                walk(payload, prefix, &mut digests)?;
            }
        } else {
            let digest = hash_file(&payload.join(path))?;
            ensure!(
                pin.is_none_or(|pin| pin == digest),
                "{path}: payload hash differs from the pinned SHA-256"
            );
            digests.insert(path.to_owned(), digest);
        }
    }
    Ok(digests
        .into_iter()
        .map(|(name, digest)| {
            let mut entry = file_component(reference, &name, &digest);
            if lazy.contains(&name) {
                entry["properties"] = json!([{ "name": "literaw:delivery", "value": "lazy-cdn" }]);
            }
            entry
        })
        .collect())
}

fn component(item: &Component, reference: &str, payload: Option<&Path>) -> Result<Value> {
    let kind = match item.kind.as_str() {
        "cargo" | "npm" | "native-dll" | "redistributable" => "library",
        "model" => "machine-learning-model",
        _ => "data",
    };
    let mut entry = json!({
        "type": kind,
        "bom-ref": reference,
        "name": item.name,
        "version": item.version,
        "scope": if item.scope == Scope::Required { "required" } else { "excluded" },
    });
    if let Some(purl) = &item.purl {
        entry["purl"] = json!(purl);
    }
    if let Some(license) = &item.licenses {
        entry["licenses"] = if license.contains("LicenseRef-") {
            let texts: Vec<_> = item
                .license_texts
                .values()
                .flatten()
                .map(|text| text.replace("\r\n", "\n"))
                .collect();
            json!([{ "license": { "name": license, "text": { "content": texts.join("\n\n") } } }])
        } else {
            json!([{ "expression": license }])
        };
    }
    if let Some(copyright) = &item.copyright {
        entry["copyright"] = json!(copyright.replace("\r\n", "\n"));
    }
    if let Some(url) = &item.source_url {
        entry["externalReferences"] = json!([{ "type": "website", "url": url }]);
    }
    let mut properties = Vec::new();
    let mut property = |name: &str, value: &str| {
        properties.push(json!({ "name": name, "value": value }));
    };
    if let Some(chosen) = &item.chosen {
        property("literaw:license.chosen", chosen);
    }
    if let Some(model) = &item.model {
        for (name, key) in [
            ("literaw:license.code", "code"),
            ("literaw:license.dataset", "dataset"),
            ("literaw:gate.verdict", "verdict"),
        ] {
            property(name, model[key].as_str().unwrap_or_default());
        }
    }
    if !properties.is_empty() {
        entry["properties"] = json!(properties);
    }
    let files = files(item, reference, payload)?;
    if !files.is_empty() {
        entry["components"] = json!(files);
    }
    Ok(entry)
}

/// The pinned generator versions.
fn tools() -> Result<Value> {
    let toolchain: toml::Value = toml::from_str(TOOLCHAIN)?;
    let cargo = toolchain["toolchain"]["channel"]
        .as_str()
        .context("rust-toolchain.toml has no channel")?;
    let package: Value = serde_json::from_str(PACKAGE)?;
    let pnpm = package["packageManager"]
        .as_str()
        .and_then(|value| value.strip_prefix("pnpm@"))
        .context("package.json does not pin pnpm")?;
    Ok(json!(
        [
            ("notices", env!("CARGO_PKG_VERSION")),
            ("cargo-about", CARGO_ABOUT),
            ("cargo", cargo),
            ("pnpm", pnpm),
        ]
        .map(|(name, version)| json!({ "type": "application", "name": name, "version": version }))
    ))
}

pub struct Build<'a> {
    pub version: &'a str,
    pub timestamp: &'a str,
    pub payload: Option<&'a Path>,
    pub artifacts: &'a [PathBuf],
}

pub fn render(inventory: &Inventory, build: &Build) -> Result<String> {
    let app = format!("pkg:generic/literaw-studio@{}", build.version);
    let mut root = json!({
        "type": "application",
        "bom-ref": app,
        "name": "LiteRAW Studio",
        "version": build.version,
        "purl": app,
    });
    if let Some(payload) = build.payload {
        root["hashes"] = hashes(&hash_file(&payload.join("literaw-studio.exe"))?);
    }

    // The inventory key is the purl, or kind:name@version: both make a stable bom-ref.
    let mut sorted: Vec<_> = inventory.components.iter().collect();
    sorted.sort_by_cached_key(|(reference, item)| {
        (
            item.kind.clone(),
            item.purl.clone().unwrap_or_else(|| item.name.clone()),
            item.version.clone(),
            (*reference).clone(),
        )
    });
    let mut components = Vec::new();
    for (reference, item) in sorted {
        components.push(component(item, reference, build.payload)?);
    }
    for path in build.artifacts {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("artifact has no file name")?;
        let mut entry = file_component(&app, name, &hash_file(path)?);
        entry["scope"] = json!("required");
        components.push(entry);
    }

    let mut used = BTreeSet::new();
    let mut graph = BTreeMap::new();
    for (reference, item) in &inventory.components {
        let depends_on: Vec<_> = item
            .depends_on
            .iter()
            .filter(|dep| *dep != reference && inventory.components.contains_key(*dep))
            .collect();
        used.extend(depends_on.iter().copied());
        graph.insert(reference.clone(), json!(depends_on));
    }
    // Whatever nothing else depends on hangs off the application.
    let roots: Vec<_> = inventory
        .components
        .keys()
        .filter(|reference| !used.contains(reference))
        .collect();
    graph.insert(app.clone(), json!(roots));
    let dependencies: Vec<_> = graph
        .into_iter()
        .map(|(reference, depends_on)| json!({ "ref": reference, "dependsOn": depends_on }))
        .collect();

    let serial = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("https://literaw.example/sbom/windows-x64/{}", build.version).as_bytes(),
    );
    let bom = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "serialNumber": format!("urn:uuid:{serial}"),
        "version": 1,
        "metadata": {
            "timestamp": build.timestamp,
            "component": root,
            "tools": { "components": tools()? },
        },
        "components": components,
        "dependencies": dependencies,
    });
    validate(&bom)?;
    Ok(serde_json::to_string_pretty(&bom)? + "\n")
}

pub fn validate(bom: &Value) -> Result<()> {
    let mut schemas = BTreeMap::new();
    for (name, text) in SCHEMAS {
        let line = format!("{}  {name}", sha256(text.as_bytes()));
        ensure!(
            SUMS.lines().any(|pinned| pinned == line),
            "vendored schema {name} does not match SHA256SUMS"
        );
        schemas.insert(name, serde_json::from_str::<Value>(text)?);
    }
    let registry = jsonschema::Registry::new()
        .extend(
            schemas
                .iter()
                .map(|(name, schema)| (format!("{SCHEMA_BASE}{name}"), schema.clone())),
        )?
        .prepare()?;
    let validator = jsonschema::options()
        .with_registry(&registry)
        .should_validate_formats(true)
        .build(&schemas["bom-1.6.schema.json"])?;
    let errors: Vec<_> = validator
        .iter_errors(bom)
        .take(10)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    ensure!(
        errors.is_empty(),
        "invalid CycloneDX 1.6:\n{}",
        errors.join("\n")
    );
    Ok(())
}
