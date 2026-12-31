use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Excluded,
    Required,
}

#[derive(Default, Serialize)]
pub struct Component {
    pub name: String,
    pub version: String,
    pub purl: Option<String>,
    pub kind: String,
    pub scope: Scope,
    pub licenses: Option<String>,
    pub copyright: Option<String>,
    pub source_url: Option<String>,
    pub license_texts: BTreeMap<String, BTreeSet<String>>,
    pub shipped_files: Vec<Value>,
    pub obligations: BTreeSet<String>,
    pub depends_on: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_offer: Option<String>,
}

#[derive(Default)]
pub struct Inventory {
    pub components: BTreeMap<String, Component>,
    pub errors: BTreeSet<String>,
}

impl Inventory {
    pub fn reject(&mut self, name: &str, reason: impl std::fmt::Display) {
        self.errors.insert(format!("{name}: {reason}"));
    }

    pub fn add(&mut self, mut item: Component) {
        let key = item
            .purl
            .clone()
            .unwrap_or_else(|| format!("{}:{}@{}", item.kind, item.name, item.version));
        if let Some(existing) = self.components.get_mut(&key) {
            if item.scope == Scope::Required && existing.scope == Scope::Excluded {
                std::mem::swap(existing, &mut item);
            }
            if item.scope == existing.scope && existing.licenses != item.licenses {
                self.errors
                    .insert(format!("{key}: conflicting license declarations"));
            }
            for (id, texts) in item.license_texts {
                existing.license_texts.entry(id).or_default().extend(texts);
            }
            existing.obligations.extend(item.obligations);
            existing.depends_on.extend(item.depends_on);
            for file in item.shipped_files {
                if !existing.shipped_files.contains(&file) {
                    existing.shipped_files.push(file);
                }
            }
        } else {
            self.components.insert(key, item);
        }
    }
}
