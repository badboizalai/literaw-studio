use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::body::Bytes;

const SAMPLE: &[u8] = include_bytes!("../fixtures/installer.txt");
const UNSIGNED_SAMPLE: &[u8] = b"Unsigned fixture for updater transport tests.\n";

#[derive(Clone)]
pub(crate) struct Asset {
    pub(crate) body: Bytes,
    pub(crate) signature: String,
}

pub(crate) struct Fixtures {
    pub(crate) valid: Asset,
    pub(crate) bad_signature: String,
    pub(crate) next_signature: String,
    pub(crate) unknown_signature: String,
    pub(crate) unsigned: Asset,
    pub(crate) fails: Option<Asset>,
}

impl Fixtures {
    pub(crate) fn load(dir: Option<&Path>, keys: &Path) -> Result<Self> {
        let (valid, unsigned, fails) = if let Some(dir) = dir {
            (
                read_installer(&dir.join("installer.exe"))?,
                read_optional_installer(&dir.join("installer-unsigned.exe"))?
                    .unwrap_or_else(|| Bytes::from_static(UNSIGNED_SAMPLE)),
                read_optional_installer(&dir.join("installer-fails.exe"))?,
            )
        } else {
            (
                Bytes::from_static(SAMPLE),
                Bytes::from_static(UNSIGNED_SAMPLE),
                None,
            )
        };

        fs::create_dir_all(keys)?;
        let work = tempfile::tempdir()?;
        let current = Key::load_or_generate(keys, work.path(), "current")?;
        let next = Key::load_or_generate(keys, work.path(), "next")?;
        let unknown = Key::generate(work.path(), "unknown")?;

        let fixtures = Self {
            bad_signature: current.sign(b"Signature covers a different file.")?,
            next_signature: next.sign(&valid)?,
            unknown_signature: unknown.sign(&valid)?,
            valid: current.asset(valid)?,
            unsigned: current.asset(unsigned)?,
            fails: fails.map(|bytes| current.asset(bytes)).transpose()?,
        };

        current.export_public(keys, "current")?;
        next.export_public(keys, "next")?;
        unknown.export_public(keys, "unknown")?;
        Ok(fixtures)
    }
}

fn read_installer(path: &Path) -> Result<Bytes> {
    let file = fs::read(path).with_context(|| format!("read fixture {}", path.display()))?;
    ensure!(!file.is_empty(), "empty fixture: {}", path.display());
    Ok(file.into())
}

fn read_optional_installer(path: &Path) -> Result<Option<Bytes>> {
    path.try_exists()?.then(|| read_installer(path)).transpose()
}

struct Key {
    public: PathBuf,
    secret: PathBuf,
}

impl Key {
    fn load_or_generate(keys: &Path, work: &Path, id: &str) -> Result<Self> {
        let secret = keys.join(format!("{id}.key"));
        if !secret.try_exists()? {
            return Self::generate(work, id);
        }
        let public = keys.join(format!("{id}.pub"));
        ensure!(public.is_file(), "missing public key: {}", public.display());
        Ok(Self { public, secret })
    }

    fn generate(dir: &Path, id: &str) -> Result<Self> {
        let public = dir.join(format!("{id}.pub"));
        let secret = dir.join(format!("{id}.key"));
        run_minisign(
            Command::new("minisign")
                .args(["-G", "-W", "-p"])
                .arg(&public)
                .arg("-s")
                .arg(&secret),
        )?;
        Ok(Self { public, secret })
    }

    fn export_public(&self, dir: &Path, id: &str) -> Result<()> {
        let bytes = fs::read(&self.public)?;
        let public = dir.join(format!("{id}.pub"));
        if self.public != public {
            fs::write(public, &bytes)?;
        }
        fs::write(dir.join(format!("{id}.pub.b64")), STANDARD.encode(bytes))?;
        Ok(())
    }

    fn sign(&self, bytes: &[u8]) -> Result<String> {
        let work = tempfile::tempdir()?;
        let payload = work.path().join("payload");
        let signature = work.path().join("payload.minisig");
        fs::write(&payload, bytes)?;
        run_minisign(
            Command::new("minisign")
                .args(["-S", "-s"])
                .arg(&self.secret)
                .arg("-m")
                .arg(&payload)
                .arg("-x")
                .arg(&signature),
        )?;
        Ok(STANDARD.encode(fs::read(signature)?))
    }

    fn asset(&self, body: Bytes) -> Result<Asset> {
        Ok(Asset {
            signature: self.sign(&body)?,
            body,
        })
    }
}

fn run_minisign(command: &mut Command) -> Result<()> {
    let result = command
        .output()
        .context("run minisign (required on PATH)")?;
    ensure!(
        result.status.success(),
        "minisign: {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(())
}
