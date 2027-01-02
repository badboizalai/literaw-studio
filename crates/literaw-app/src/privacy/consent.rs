//! Local opt-in decisions and audit records (SPEC-D06).

use literaw_core::settings::{Locale, Settings, SettingsStore, StoreError};
use literaw_io::sidecar::now_rfc3339_utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub const POLICY_VERSION: &str = "1.0.0";
const LOG_NAME: &str = "consent-log.jsonl";

// Serialize consent changes across the settings reset command and ConsentStore instances.
static CONSENT_WRITES: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    CrashReports,
    Telemetry,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentSource {
    FirstRunDialog,
    Settings,
    PolicyMajorReset,
}

#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("consent log I/O: {0}")]
    Io(#[from] io::Error),
    #[error("consent log JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Settings(#[from] StoreError),
    #[error("purpose unavailable")]
    Unavailable,
    #[error("settings schema is newer than supported")]
    ReadOnly,
}

pub struct ConsentStore {
    settings: Arc<SettingsStore>,
    log: PathBuf,
    crash_available: bool,
}

impl ConsentStore {
    /// Opens the consent store and revokes choices from older policy majors.
    /// An old policy grants nothing even if persisting its revocation fails.
    #[must_use]
    pub fn open(settings: Arc<SettingsStore>, log: PathBuf, crash_available: bool) -> Self {
        let store = Self {
            settings,
            log,
            crash_available,
        };
        let _guard = CONSENT_WRITES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = store.settings.get();
        let saved_major = policy_major(before.privacy.consent_version.as_deref());
        if saved_major.is_some()
            && saved_major < policy_major(Some(POLICY_VERSION))
            && (before.privacy.crash_reports || before.privacy.telemetry)
        {
            if let Ok((after, _)) = store.settings.update_internal(|s| {
                s.privacy.crash_reports = false;
                s.privacy.telemetry = false;
            }) {
                log_revocations(&store.log, &before, &after, ConsentSource::PolicyMajorReset);
            } else {
                tracing::warn!("could not persist the consent policy reset");
            }
        }
        store
    }

    #[must_use]
    pub fn crash_allowed(&self) -> bool {
        let privacy = self.settings.get().privacy;
        self.crash_available
            && !privacy.air_gapped
            && privacy.crash_reports
            && current_policy(privacy.consent_version.as_deref())
    }

    #[must_use]
    pub fn needs_prompt(&self) -> bool {
        let version = self.settings.get().privacy.consent_version;
        self.crash_available
            && policy_major(version.as_deref()) < policy_major(Some(POLICY_VERSION))
    }

    /// Records a consent decision. New grants take effect only after the log is synced.
    ///
    /// # Errors
    /// Returns an error for unavailable purposes, read-only settings, or a failed grant log or
    /// settings write. Failed revocation log writes are warnings.
    pub fn set(
        &self,
        crash: bool,
        telemetry: bool,
        source: ConsentSource,
    ) -> Result<String, PrivacyError> {
        if telemetry || (crash && !self.crash_available) {
            return Err(PrivacyError::Unavailable);
        }
        let _guard = CONSENT_WRITES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.settings.is_read_only_on_disk() {
            return Err(PrivacyError::ReadOnly);
        }
        let mut before = self.settings.get();
        let version = before.privacy.consent_version.as_deref();
        if before.privacy.crash_reports == crash
            && !before.privacy.telemetry
            && version == Some(POLICY_VERSION)
        {
            return Ok(POLICY_VERSION.into());
        }
        let grant = crash && (!before.privacy.crash_reports || !current_policy(version));
        let at = now_rfc3339_utc();

        // A saved telemetry flag from a hand-edited settings file can coexist with a crash grant.
        if grant && before.privacy.telemetry {
            let (after, _) = self
                .settings
                .update_internal(|s| s.privacy.telemetry = false)?;
            log_revocations(&self.log, &before, &after, source);
            before = after;
        }
        if grant {
            append_record(
                &self.log,
                Purpose::CrashReports,
                true,
                &at,
                before.locale,
                source,
            )?;
        }
        let (after, _) = self.settings.update_internal(|s| {
            s.privacy.crash_reports = crash;
            s.privacy.telemetry = false;
            s.privacy.consent_version = Some(POLICY_VERSION.into());
            s.privacy.consent_at = Some(at);
        })?;
        log_revocations(&self.log, &before, &after, source);
        Ok(POLICY_VERSION.into())
    }

    /// Resets the privacy section and records revocations after the settings are saved.
    ///
    /// # Errors
    /// Returns an error if saving settings fails.
    pub fn reset(&self) -> Result<(Settings, Vec<String>), StoreError> {
        reset_privacy(&self.settings, &self.log)
    }
}

pub(crate) fn reset_settings(store: &SettingsStore) -> Result<(Settings, Vec<String>), StoreError> {
    reset_privacy(store, &store.path().with_file_name(LOG_NAME))
}

fn reset_privacy(store: &SettingsStore, log: &Path) -> Result<(Settings, Vec<String>), StoreError> {
    let _guard = CONSENT_WRITES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let before = store.get();
    let result = store.reset_section("privacy")?;
    log_revocations(log, &before, &result.0, ConsentSource::Settings);
    Ok(result)
}

fn current_policy(version: Option<&str>) -> bool {
    policy_major(version).is_some_and(|major| Some(major) == policy_major(Some(POLICY_VERSION)))
}

/// Policy versions use the numeric major.minor.patch form required by the record schema.
fn policy_major(version: Option<&str>) -> Option<u64> {
    let number = |part: &str| {
        if part.starts_with('+') || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        part.parse::<u64>().ok()
    };
    let mut parts = version?.split('.');
    let major = number(parts.next()?)?;
    number(parts.next()?)?;
    number(parts.next()?)?;
    parts.next().is_none().then_some(major)
}

fn log_revocations(log: &Path, before: &Settings, after: &Settings, source: ConsentSource) {
    let at = now_rfc3339_utc();
    for (purpose, revoked) in [
        (
            Purpose::CrashReports,
            before.privacy.crash_reports && !after.privacy.crash_reports,
        ),
        (
            Purpose::Telemetry,
            before.privacy.telemetry && !after.privacy.telemetry,
        ),
    ] {
        if revoked && append_record(log, purpose, false, &at, before.locale, source).is_err() {
            tracing::warn!(?purpose, "could not log consent revocation");
        }
    }
}

#[derive(Serialize)]
struct ConsentRecord<'a> {
    v: u8,
    purpose: Purpose,
    granted: bool,
    policy_version: &'static str,
    at: &'a str,
    ui_locale: Locale,
    source: ConsentSource,
}

fn append_record(
    path: &Path,
    purpose: Purpose,
    granted: bool,
    at: &str,
    ui_locale: Locale,
    source: ConsentSource,
) -> Result<(), PrivacyError> {
    let mut bytes = serde_json::to_vec(&ConsentRecord {
        v: 1,
        purpose,
        granted,
        policy_version: POLICY_VERSION,
        at,
        ui_locale,
        source,
    })?;
    bytes.push(b'\n');
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}
