//! `licenses/notices.json` (contracts/notices.schema.json).

use std::collections::BTreeMap;

use anyhow::Result;
use serde_json::{Map, Value, json};

use super::{Release, attribution};

pub fn render(release: &Release, version: &str, generated: &str) -> Result<String> {
    let components: Vec<Value> = release
        .items
        .iter()
        .map(|item| {
            let component = item.component;
            let mut entry = Map::new();
            let mut put = |key: &str, value: Value| {
                entry.insert(key.to_owned(), value);
            };
            put("name", json!(component.name));
            put("version", json!(component.version));
            put("group", json!(item.group));
            put("spdx", json!(component.licenses));
            put("text_paths", json!(item.files));
            if let Some(copyright) = &component.copyright {
                put("copyright", json!(copyright.replace("\r\n", "\n")));
            }
            if let Some(url) = &component.source_url {
                put("source_url", json!(url));
            }
            if let Some(attribution) = attribution(component) {
                put("attribution", json!(attribution));
            }
            if component.source_offer.is_some() {
                put("note_key", json!("common.licenses.libraw_note"));
            }
            if let Some(model) = &component.model {
                let files: Vec<_> = component
                    .shipped_files
                    .iter()
                    .map(|file| json!({ "name": file["name"], "size": file["size"] }))
                    .collect();
                put("model_id", json!(component.name));
                put("model_files", json!(files));
                put("model_revoked", model["revoked"].clone());
                put(
                    "model_licenses",
                    json!({
                        "code": model["code"],
                        "weights": model["weights"],
                        "dataset": model["dataset"],
                    }),
                );
            }
            Value::Object(entry)
        })
        .collect();
    let mut licenses = BTreeMap::new();
    for text in &release.texts {
        licenses.entry(&text.id).or_insert(&text.file);
    }
    let notices = json!({
        "v": 1,
        "app_version": version,
        "generated": generated,
        "components": components,
        "licenses": licenses,
    });
    Ok(serde_json::to_string_pretty(&notices)? + "\n")
}
