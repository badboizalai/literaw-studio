use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use super::{REPO, json, read, toml::Overrides};
use crate::{
    model::{Component, Inventory, Scope},
    policy,
};

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: BTreeSet<String>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    license: Option<String>,
    repository: Option<String>,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    root: Option<String>,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Edge>,
}

#[derive(Deserialize)]
struct Edge {
    pkg: String,
    dep_kinds: Vec<DepKind>,
}

#[derive(Deserialize)]
struct DepKind {
    kind: Option<String>,
}

#[derive(Deserialize)]
struct About {
    licenses: Vec<Evidence>,
}

#[derive(Deserialize)]
struct Evidence {
    id: String,
    text: String,
    used_by: Vec<UsedBy>,
}

#[derive(Deserialize)]
struct UsedBy {
    #[serde(rename = "crate")]
    package: AboutPackage,
}

#[derive(Deserialize)]
struct AboutPackage {
    name: String,
    version: String,
}

fn metadata(root: &Path, fixture: bool) -> Result<Metadata> {
    if fixture {
        return json(&root.join("cargo-metadata-windows.json"));
    }
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            "x86_64-pc-windows-msvc",
            "--manifest-path",
            "crates/literaw-app/Cargo.toml",
        ])
        .current_dir(root)
        .output()
        .context("run Cargo metadata for the Windows release")?;
    ensure!(
        output.status.success(),
        "Windows Cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).context("parse Cargo metadata")
}

/// What Cargo really compiles into the Windows release. `cargo metadata` also lists
/// dependencies that only another workspace member's features switch on.
fn built(root: &Path) -> Result<BTreeSet<String>> {
    let output = Command::new("cargo")
        .args([
            "tree",
            "--locked",
            "--manifest-path",
            "crates/literaw-app/Cargo.toml",
            "--target",
            "x86_64-pc-windows-msvc",
            "--edges",
            "normal,no-proc-macro",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(root)
        .output()
        .context("run cargo tree for the Windows release")?;
    ensure!(
        output.status.success(),
        "Windows cargo tree: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let version = words.next()?.strip_prefix('v')?;
            Some(purl(name, version))
        })
        .collect())
}

fn reachable<'a>(
    root: &'a str,
    nodes: &BTreeMap<&str, &'a Node>,
    follow: impl Fn(&Edge) -> bool,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if seen.insert(id)
            && let Some(node) = nodes.get(id)
        {
            pending.extend(
                node.deps
                    .iter()
                    .filter(|edge| follow(edge))
                    .map(|edge| edge.pkg.as_str()),
            );
        }
    }
    seen
}

fn purl(name: &str, version: &str) -> String {
    format!("pkg:cargo/{name}@{version}")
}

type TextsByPackage = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

fn license_texts(root: &Path, fixture: bool, about: Option<&Path>) -> Result<TextsByPackage> {
    let about_path = root.join(if fixture {
        "cargo-about.json"
    } else {
        "target/notices/cargo-about.json"
    });
    let about: About = json(about.unwrap_or(&about_path))?;
    let mut texts = TextsByPackage::new();
    for entry in about.licenses {
        if !entry.text.trim().is_empty() {
            for user in entry.used_by {
                texts
                    .entry(purl(&user.package.name, &user.package.version))
                    .or_default()
                    .entry(entry.id.clone())
                    .or_default()
                    .insert(entry.text.clone());
            }
        }
    }
    Ok(texts)
}

pub fn collect(
    root: &Path,
    fixture: bool,
    about: Option<&Path>,
    overrides: &Overrides,
    inventory: &mut Inventory,
) -> Result<()> {
    let metadata = metadata(root, fixture)?;
    let release = metadata
        .resolve
        .root
        .as_deref()
        .context("Cargo metadata has no release root")?;
    let nodes: BTreeMap<_, _> = metadata
        .resolve
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let packages: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .map(|package| (package.id.as_str(), package))
        .collect();
    let all = reachable(release, &nodes, |_| true);
    let shipped = reachable(release, &nodes, |edge| {
        edge.dep_kinds.iter().any(|kind| kind.kind.is_none())
            && packages.get(edge.pkg.as_str()).is_some_and(|pkg| {
                !pkg.targets
                    .iter()
                    .any(|target| target.kind.iter().any(|kind| kind == "proc-macro"))
            })
    });
    let built = (!fixture).then(|| built(root)).transpose()?;
    let mut texts = license_texts(root, fixture, about)?;
    let deny = if fixture {
        Path::new(REPO).join("deny.toml")
    } else {
        root.join("deny.toml")
    };
    let deny: toml::Value = toml::from_str(&read(&deny)?).context("parse Cargo license policy")?;
    let allow = deny
        .get("licenses")
        .and_then(|licenses| licenses.get("allow"))
        .and_then(toml::Value::as_array)
        .context("deny.toml has no licenses.allow")?;

    for id in all {
        if metadata.workspace_members.contains(id) {
            continue;
        }
        let package = packages
            .get(id)
            .with_context(|| format!("missing Cargo package {id}"))?;
        let purl = purl(&package.name, &package.version);
        let license_texts = texts.remove(&purl).unwrap_or_default();
        let licenses = overrides.get(&purl).cloned().or_else(|| {
            package.license.as_deref().map(|license| {
                // Before SPDX expressions, Cargo accepted a slash for alternative licenses.
                license
                    .replace('/', " OR ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        });
        let compiled = built.as_ref().is_none_or(|built| built.contains(&purl));
        let scope = if shipped.contains(id) && compiled {
            if let Err(error) = policy::select(
                licenses.as_deref(),
                |req| allow.iter().any(|allowed| allowed.as_str() == Some(req)),
                Some(&license_texts),
            ) {
                inventory.reject(&package.name, error);
            }
            Scope::Required
        } else {
            Scope::Excluded
        };
        let depends_on = nodes
            .get(id)
            .into_iter()
            .flat_map(|node| &node.deps)
            .filter(|edge| !metadata.workspace_members.contains(&edge.pkg))
            .filter_map(|edge| packages.get(edge.pkg.as_str()))
            .map(|dep| self::purl(&dep.name, &dep.version))
            .collect();
        inventory.add(Component {
            name: package.name.clone(),
            version: package.version.clone(),
            purl: Some(purl),
            kind: "cargo".to_owned(),
            scope,
            licenses,
            source_url: package
                .repository
                .clone()
                .or_else(|| Some(format!("https://crates.io/crates/{}", package.name))),
            license_texts,
            depends_on,
            ..Component::default()
        });
    }
    Ok(())
}
