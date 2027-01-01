//! Release notices: one document model rendered as TXT, HTML, Markdown and JSON.

mod html;
mod json;
mod md;
mod txt;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use anyhow::{Context, Result};

use crate::{
    model::{Component, Inventory, Scope},
    sources::{REPO, read},
};

enum Block {
    Heading(u8, String),
    /// Verbatim text: every renderer keeps it preformatted, so data never becomes markup.
    Pre(String),
}

struct Text {
    id: String,
    file: String,
    body: String,
    used_by: BTreeSet<String>,
}

struct Item<'a> {
    group: &'static str,
    component: &'a Component,
    files: Vec<String>,
}

struct LibRaw {
    offer: String,
    replace: String,
    license: String,
}

pub struct Release<'a> {
    items: Vec<Item<'a>>,
    texts: Vec<Text>,
    libraw: Option<LibRaw>,
}

const GROUPS: [(&str, &str); 5] = [
    ("library", "Libraries"),
    ("dll", "Native libraries and redistributables"),
    ("data", "Data"),
    ("font", "Fonts"),
    ("model", "AI models"),
];

fn group(kind: &str) -> &'static str {
    match kind {
        "cargo" | "npm" => "library",
        "native-dll" | "redistributable" => "dll",
        "font" => "font",
        "model" => "model",
        _ => "data",
    }
}

/// Line endings differ between checkouts; outputs must not.
fn normalize(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn label(component: &Component) -> String {
    format!("{} {}", component.name, component.version)
}

impl<'a> Release<'a> {
    pub fn new(inventory: &'a Inventory, root: &Path, fixture: bool) -> Result<Self> {
        let shipped: Vec<_> = inventory
            .components
            .values()
            .filter(|component| component.scope == Scope::Required)
            .collect();

        // Identical texts are printed once.
        let mut bodies = BTreeMap::<String, (&str, BTreeSet<String>)>::new();
        for component in &shipped {
            for (id, texts) in &component.license_texts {
                for body in texts {
                    let entry = bodies
                        .entry(normalize(body))
                        .or_insert_with(|| (id, BTreeSet::new()));
                    entry.0 = entry.0.min(id);
                    entry.1.insert(label(component));
                }
            }
        }
        let mut texts: Vec<_> = bodies
            .into_iter()
            .map(|(body, (id, used_by))| Text {
                id: id.to_owned(),
                file: String::new(),
                body,
                used_by,
            })
            .collect();
        texts.sort_by(|a, b| (&a.id, &a.body).cmp(&(&b.id, &b.body)));
        let mut count = BTreeMap::<String, u32>::new();
        for text in &mut texts {
            let stem = text.id.replace(
                |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-')),
                "-",
            );
            let n = count.entry(stem.to_ascii_lowercase()).or_default();
            *n += 1;
            text.file = match *n {
                1 => format!("texts/{stem}.txt"),
                n => format!("texts/{stem}-{n}.txt"),
            };
        }

        let mut items: Vec<_> = shipped
            .into_iter()
            .map(|component| {
                let own: BTreeSet<_> = component
                    .license_texts
                    .values()
                    .flatten()
                    .map(|body| normalize(body))
                    .collect();
                Item {
                    group: group(&component.kind),
                    component,
                    files: texts
                        .iter()
                        .filter(|text| own.contains(&text.body))
                        .map(|text| text.file.clone())
                        .collect(),
                }
            })
            .collect();
        items.sort_by_cached_key(|item| {
            (
                GROUPS.iter().position(|(id, _)| *id == item.group),
                item.component.name.to_lowercase(),
                item.component.version.clone(),
                item.component.purl.clone(),
            )
        });

        let mut libraw = None;
        if let Some(component) = items
            .iter()
            .map(|item| item.component)
            .find(|component| component.source_offer.is_some())
        {
            let dir =
                if fixture { Path::new(REPO) } else { root }.join("third_party/libraw-notices");
            libraw = Some(LibRaw {
                offer: normalize(&read(&dir.join("SOURCE-OFFER.txt"))?),
                replace: normalize(&read(&dir.join("REPLACE_DLL.md"))?),
                license: component
                    .license_texts
                    .values()
                    .flatten()
                    .next()
                    .map(|body| normalize(body))
                    .context("LibRaw has no license text")?,
            });
        }
        Ok(Self {
            items,
            texts,
            libraw,
        })
    }

    fn blocks(&self, title: String) -> Vec<Block> {
        let mut blocks = vec![Block::Heading(1, title)];
        for (group, heading) in GROUPS {
            let mut items = self
                .items
                .iter()
                .filter(|item| item.group == group)
                .peekable();
            if items.peek().is_none() {
                continue;
            }
            blocks.push(Block::Heading(2, heading.to_owned()));
            blocks.extend(items.map(|item| Block::Pre(entry(item))));
        }
        if let Some(libraw) = &self.libraw {
            blocks.push(Block::Heading(2, "LibRaw (LGPL-2.1-only)".to_owned()));
            blocks.push(Block::Pre(libraw.offer.clone()));
            blocks.push(Block::Pre(libraw.replace.clone()));
        }
        blocks.push(Block::Heading(2, "License texts".to_owned()));
        for text in &self.texts {
            blocks.push(Block::Heading(3, format!("{} ({})", text.id, text.file)));
            let used_by: Vec<_> = text.used_by.iter().map(String::as_str).collect();
            blocks.push(Block::Pre(format!("Used by: {}", used_by.join(", "))));
            blocks.push(Block::Pre(text.body.clone()));
        }
        blocks
    }

    /// Drift-checked repository copy: no version, time or artifact hash.
    pub fn markdown(&self) -> String {
        md::render(&self.blocks("Third-party notices — LiteRAW Studio".to_owned()))
    }

    /// Every installer file, as (relative path, contents).
    pub fn files(&self, version: &str, generated: &str) -> Result<Vec<(String, String)>> {
        let blocks = self.blocks(format!("Third-party notices — LiteRAW Studio {version}"));
        let mut files = vec![
            ("THIRD_PARTY_NOTICES.txt".to_owned(), txt::render(&blocks)),
            ("THIRD_PARTY_NOTICES.html".to_owned(), html::render(&blocks)),
            (
                "notices.json".to_owned(),
                json::render(self, version, generated)?,
            ),
        ];
        files.extend(
            self.texts
                .iter()
                .map(|text| (text.file.clone(), format!("{}\n", text.body))),
        );
        if let Some(libraw) = &self.libraw {
            files.extend(
                [
                    ("LibRaw/SOURCE-OFFER.txt", &libraw.offer),
                    ("LibRaw/REPLACE_DLL.md", &libraw.replace),
                    ("LibRaw/LICENSE.LGPL", &libraw.license),
                ]
                .map(|(path, body)| (path.to_owned(), format!("{body}\n"))),
            );
        }
        Ok(files)
    }
}

fn attribution(component: &Component) -> Option<String> {
    if let Some(model) = &component.model {
        return model["attribution"].as_str().map(str::to_owned);
    }
    component.obligations.contains("attribution").then(|| {
        [&component.copyright, &component.source_url]
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join(" — ")
    })
}

fn entry(item: &Item) -> String {
    let component = item.component;
    let mut lines = vec![label(component)];
    let mut line = |name: &str, value: Option<&str>| {
        if let Some(value) = value {
            lines.push(format!("  {name}: {}", value.replace('\n', "\n    ")));
        }
    };
    line("License", component.licenses.as_deref());
    line("Chosen license", component.chosen.as_deref());
    line(
        "Copyright",
        component.copyright.as_deref().map(normalize).as_deref(),
    );
    line("Source", component.source_url.as_deref());
    line("Attribution", attribution(component).as_deref());
    if let Some(model) = &component.model {
        let id = |kind: &str| model[kind].as_str().unwrap_or_default();
        line(
            "Model licenses",
            Some(&format!(
                "code: {}, weights: {}, dataset: {}",
                id("code"),
                id("weights"),
                id("dataset")
            )),
        );
    }
    line("License text", Some(&item.files.join(", ")));
    lines.join("\n")
}
