//! The check request and what its response means (REQ-D03-03, 05, 06, 07). No I/O here.

use std::collections::BTreeMap;

use semver::Version;
use serde::Deserialize;

use super::{
    Channel, LicenseMajorLimit, ManifestProblem, NetOffReason, UpdateFailure, UpdateSettings,
    UpdateState,
};

/// `platforms.*.size` maximum of the manifest schema.
const MAX_INSTALLER_BYTES: u32 = 160 * 1024 * 1024;
const MAX_NOTES_CHARS: usize = 4000;

#[derive(Debug, PartialEq, Eq)]
pub struct CheckRequest {
    pub url: String,
    /// Everything the client adds (`contracts/update-endpoint.md` §1); nothing else may be sent.
    pub headers: [(&'static str, String); 3],
}

#[must_use]
pub fn build_request(
    base_url: &str,
    channel: Channel,
    current_version: &str,
    bucket: u8,
) -> CheckRequest {
    let channel = match channel {
        Channel::Stable => "stable",
        Channel::Beta => "beta",
    };
    CheckRequest {
        url: format!("{base_url}/v1/{channel}/windows-x86_64/{current_version}"),
        headers: [
            ("User-Agent", format!("LiteRAW/{current_version}")),
            ("X-Install-Bucket", bucket.to_string()),
            ("Accept", "application/json".to_string()),
        ],
    }
}

/// Client shape of `contracts/update-manifest.schema.json`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    pub notes: String,
    pub notes_en: Option<String>,
    pub pub_date: String,
    /// The schema allows `windows-x86_64` only.
    pub platforms: BTreeMap<String, Platform>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub signature: String,
    pub url: String,
    pub size: Option<u32>,
    pub sha256: Option<String>,
}

/// `x.y.z` with an optional `-beta.n`, `-rc.n` or `-test.n`.
fn parse_version(text: &str) -> Option<Version> {
    let v = Version::parse(text).ok()?;
    let pre = v.pre.as_str();
    let pre_ok = pre.is_empty()
        || pre.split_once('.').is_some_and(|(tag, n)| {
            matches!(tag, "beta" | "rc" | "test") && n.bytes().all(|b| b.is_ascii_digit())
        });
    (v.build.is_empty() && pre_ok).then_some(v)
}

/// Validates the manifest; the installer URL must live under `download_origin`.
///
/// # Errors
/// [`UpdateFailure::Manifest`] naming what is wrong.
pub fn parse_manifest(
    body: &[u8],
    download_origin: &str,
) -> Result<(Manifest, Version), UpdateFailure> {
    let fail = |detail| UpdateFailure::Manifest { detail };
    let schema = || fail(ManifestProblem::Schema);
    let m: Manifest = serde_json::from_slice(body).map_err(|_| schema())?;
    let version = parse_version(&m.version).ok_or_else(schema)?;
    let notes_fit = |s: &str| s.chars().count() <= MAX_NOTES_CHARS;
    if !notes_fit(&m.notes)
        || !m.notes_en.as_deref().is_none_or(notes_fit)
        || m.platforms.len() != 1
    {
        return Err(schema());
    }
    let p = m.platforms.get("windows-x86_64").ok_or_else(schema)?;
    if p.signature.len() < 100 {
        return Err(schema());
    }
    if !p
        .url
        .strip_prefix(download_origin)
        .is_some_and(|rest| rest.starts_with('/'))
    {
        return Err(fail(ManifestProblem::ForeignUrl));
    }
    if p.size.is_some_and(|s| s == 0 || s > MAX_INSTALLER_BYTES) {
        return Err(fail(ManifestProblem::Size));
    }
    Ok((m, version))
}

/// What the decision depends on besides the response.
pub struct Context<'a> {
    pub current_version: &'a str,
    pub settings: &'a UpdateSettings,
    pub rolled_back_from: Option<&'a str>,
    pub limit: &'a dyn LicenseMajorLimit,
    /// UI locale, `vi` or `en`.
    pub locale: &'a str,
    /// `https://dl.<domain>`, or the loopback origin under `LITERAW_ENV=test`.
    pub download_origin: &'a str,
    pub checked_at: &'a str,
}

/// Turns the server's answer into the next [`UpdateState`]. Never offers a downgrade.
///
/// # Errors
/// `NetworkOff` for any status but 200/204, `Manifest` for an invalid body.
pub fn decide_response(
    status: u16,
    body: &[u8],
    ctx: &Context<'_>,
) -> Result<UpdateState, UpdateFailure> {
    let up_to_date = || UpdateState::UpToDate {
        checked_at: ctx.checked_at.to_string(),
    };
    match status {
        204 => return Ok(up_to_date()),
        200 => {}
        _ => {
            return Err(UpdateFailure::NetworkOff {
                reason: NetOffReason::Server,
            });
        }
    }
    let (m, version) = parse_manifest(body, ctx.download_origin)?;
    let is_offered = |text: &str| Version::parse(text).is_ok_and(|v| v == version);
    // An unparsable current version offers nothing rather than guessing.
    let newer = Version::parse(ctx.current_version).is_ok_and(|current| version > current);
    if !newer
        || (ctx.settings.channel == Channel::Stable && !version.pre.is_empty())
        || ctx.settings.skipped_versions.iter().any(|s| is_offered(s))
        || ctx.rolled_back_from.is_some_and(is_offered)
    {
        return Ok(up_to_date());
    }
    if ctx
        .limit
        .licensed_max_major()
        .is_some_and(|max| version.major > u64::from(max))
    {
        return Ok(UpdateState::NeedsLicenseUpgrade { version: m.version });
    }
    let size = m.platforms.values().next().and_then(|p| p.size);
    let notes = match m.notes_en {
        Some(en) if !en.is_empty() && (ctx.locale == "en" || m.notes.is_empty()) => en,
        _ => m.notes,
    };
    Ok(UpdateState::Available {
        version: m.version,
        notes,
        size,
    })
}
