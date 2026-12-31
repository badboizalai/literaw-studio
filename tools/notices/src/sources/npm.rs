use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;

use super::{
    json, read,
    toml::{Overrides, relative},
};
use crate::{
    model::{Component, Inventory, Scope},
    policy,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    lockfile_version: String,
    importers: BTreeMap<String, Importer>,
    packages: BTreeMap<String, serde_norway::Value>,
    snapshots: BTreeMap<String, Snapshot>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Importer {
    #[serde(default)]
    dependencies: BTreeMap<String, Reference>,
    #[serde(default)]
    dev_dependencies: BTreeMap<String, Reference>,
    #[serde(default)]
    optional_dependencies: BTreeMap<String, Reference>,
}

#[derive(Deserialize)]
struct Reference {
    version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
    #[serde(default)]
    optional_dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Trace {
    importer: String,
    bundled_modules: Vec<String>,
}

fn snapshot_key(name: &str, version: &str) -> String {
    let base = version.split('(').next().unwrap_or_default();
    if base.trim_start_matches('@').contains('@') {
        version.to_owned()
    } else {
        format!("{name}@{version}")
    }
}

fn package_key(snapshot: &str) -> &str {
    snapshot.split('(').next().unwrap_or_default()
}

fn purl(key: &str) -> String {
    format!(
        "pkg:npm/{}",
        key.replacen('@', "%40", usize::from(key.starts_with('@')))
    )
}

fn locked_packages(lock: &Lock) -> Result<BTreeMap<String, BTreeSet<String>>> {
    ensure!(
        lock.lockfile_version == "9.0",
        "unsupported pnpm lockfile version"
    );
    let importer = lock
        .importers
        .get("ui")
        .context("pnpm lockfile has no ui importer")?;
    let mut queue: Vec<_> = importer
        .dependencies
        .iter()
        .chain(&importer.dev_dependencies)
        .chain(&importer.optional_dependencies)
        .map(|(name, reference)| snapshot_key(name, &reference.version))
        .collect();
    let mut visited = BTreeSet::new();
    let mut packages = BTreeMap::<String, BTreeSet<_>>::new();
    while let Some(key) = queue.pop() {
        if !visited.insert(key.clone()) {
            continue;
        }
        let snapshot = lock
            .snapshots
            .get(&key)
            .with_context(|| format!("pnpm snapshot missing: {key}"))?;
        let package = package_key(&key);
        ensure!(
            lock.packages.contains_key(package),
            "pnpm package missing: {package}"
        );
        let deps: Vec<_> = snapshot
            .dependencies
            .iter()
            .chain(&snapshot.optional_dependencies)
            .map(|(name, version)| snapshot_key(name, version))
            .collect();
        packages
            .entry(package.to_owned())
            .or_default()
            .extend(deps.iter().map(|dep| purl(package_key(dep))));
        queue.extend(deps);
    }
    Ok(packages)
}

fn module_package(module: &str) -> Option<(&str, &str)> {
    let marker = "node_modules/";
    let start = module.rfind(marker)? + marker.len();
    let suffix = &module[start..];
    let slash = usize::from(suffix.starts_with('@'));
    let end = suffix.match_indices('/').nth(slash)?.0 + start;
    Some((&module[start..end], &module[..end]))
}

fn bundle_packages(
    root: &Path,
    fixture: bool,
    packages: &BTreeMap<String, BTreeSet<String>>,
    inventory: &mut Inventory,
) -> Result<BTreeMap<String, BTreeSet<PathBuf>>> {
    let trace: Trace = json(&root.join(if fixture {
        "vite-bundle-trace.json"
    } else {
        "node_modules/.cache/literaw/vite-bundle-trace.json"
    }))?;
    ensure!(
        trace.importer == "ui",
        "Vite trace belongs to {} instead of ui",
        trace.importer
    );
    let mut bundled = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    let mut visited = BTreeSet::new();
    for module in trace.bundled_modules {
        ensure!(relative(&module), "invalid path in Vite trace: {module}");
        let (name, package_path) = module_package(&module)
            .with_context(|| format!("invalid package module in Vite trace: {module}"))?;
        if !visited.insert(package_path.to_owned()) {
            continue;
        }
        let path = if fixture {
            root.join("installed_packages").join(name)
        } else {
            root.join(package_path)
        };
        let metadata: Value = match json(&path.join("package.json")) {
            Ok(metadata) => metadata,
            Err(error) => {
                inventory.reject(
                    name,
                    format!("cannot match Vite module to an installed pnpm package: {error}"),
                );
                continue;
            }
        };
        let version = metadata["version"].as_str().unwrap_or_default();
        let key = format!("{name}@{version}");
        if metadata["name"] != name || !packages.contains_key(&key) {
            inventory.reject(
                name,
                format!("Vite module {key} is absent from the locked pnpm ui graph"),
            );
            continue;
        }
        bundled.entry(key).or_default().insert(path);
    }
    Ok(bundled)
}

fn package_texts(path: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mut licenses = BTreeSet::new();
    let mut notices = BTreeSet::new();
    for file in fs::read_dir(path)? {
        let file = file?;
        if !file.path().is_file() {
            continue;
        }
        let name = file.file_name().to_string_lossy().to_ascii_uppercase();
        let stem = name.split(['.', '-', '_']).next().unwrap_or_default();
        let target = match stem {
            "LICENSE" | "LICENCE" | "COPYING" => &mut licenses,
            "COPYRIGHT" | "NOTICE" => &mut notices,
            _ => continue,
        };
        let text = read(&file.path())?;
        if !text.trim().is_empty() {
            target.insert(text);
        }
    }
    Ok((licenses, notices))
}

fn populate(
    component: &mut Component,
    paths: &BTreeSet<PathBuf>,
    overrides: &Overrides,
) -> Result<()> {
    let mut copyrights = BTreeSet::new();
    for path in paths {
        let metadata: Value = json(&path.join("package.json"))?;
        let license = component
            .purl
            .as_ref()
            .and_then(|purl| overrides.get(purl))
            .map(String::as_str)
            .or_else(|| metadata["license"].as_str());
        policy::select(license, |req| policy::NPM_ALLOW.contains(&req), None)?;
        ensure!(
            component
                .licenses
                .as_deref()
                .is_none_or(|existing| Some(existing) == license),
            "conflicting license metadata"
        );
        let (texts, notices) = package_texts(path)?;
        ensure!(
            !texts.is_empty(),
            "license text missing for {}",
            license.unwrap_or_default()
        );
        copyrights.extend(notices);
        copyrights.extend(metadata["copyright"].as_str().map(str::to_owned));
        component.licenses = license.map(str::to_owned);
        component
            .license_texts
            .entry(license.unwrap_or_default().to_owned())
            .or_default()
            .extend(texts);
        if let Some(repo) = metadata["repository"]
            .as_str()
            .or_else(|| metadata["repository"]["url"].as_str())
            && ["https://", "http://", "git+https://"]
                .iter()
                .any(|prefix| repo.starts_with(prefix))
        {
            component.source_url = Some(repo.trim_start_matches("git+").to_owned());
        }
    }
    if !copyrights.is_empty() {
        component.copyright = Some(copyrights.into_iter().collect::<Vec<_>>().join("\n"));
    }
    Ok(())
}

pub fn collect(
    root: &Path,
    fixture: bool,
    overrides: &Overrides,
    inventory: &mut Inventory,
) -> Result<()> {
    let lock: Lock = serde_norway::from_str(&read(&root.join("pnpm-lock.yaml"))?)
        .context("parse pnpm-lock.yaml")?;
    let packages = locked_packages(&lock)?;
    let bundled = bundle_packages(root, fixture, &packages, inventory)?;
    for (key, depends_on) in packages {
        let (name, version) = key
            .rsplit_once('@')
            .context("invalid pnpm package identity")?;
        let mut component = Component {
            name: name.to_owned(),
            version: version.to_owned(),
            purl: Some(purl(&key)),
            kind: "npm".to_owned(),
            source_url: Some(format!("https://www.npmjs.com/package/{name}/v/{version}")),
            depends_on,
            ..Component::default()
        };
        if let Some(paths) = bundled.get(&key) {
            component.scope = Scope::Required;
            if let Err(error) = populate(&mut component, paths, overrides) {
                inventory.reject(name, error);
            }
        }
        inventory.add(component);
    }
    Ok(())
}
