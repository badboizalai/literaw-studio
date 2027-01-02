//! The `LRL1.<payload>.<sig>` envelope (DEC-135) and the license payload (DEC-136).

use crate::{LicenseError, jcs::canonicalize};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// License text `LRL1.<payload_b64url>.<sig_b64url>`, from `license.lic` or the clipboard.
#[derive(Debug)]
pub struct LicenseText {
    pub(crate) payload: Vec<u8>,
    pub(crate) signature: [u8; 64],
}

impl LicenseText {
    /// Drops whitespace, also inside the text (mail clients wrap it); `=` padding is not accepted.
    ///
    /// # Errors
    /// [`LicenseError::Format`] when the text is not a well-formed license.
    pub fn parse(s: &str) -> Result<Self, LicenseError> {
        let text: String = s.split_whitespace().collect();
        let (payload, signature) = text
            .strip_prefix("LRL1.")
            .and_then(|rest| rest.split_once('.'))
            .ok_or(LicenseError::Format)?;
        let decode = |part: &str| {
            BASE64_URL_SAFE_NO_PAD
                .decode(part)
                .map_err(|_| LicenseError::Format)
        };
        Ok(Self {
            payload: decode(payload)?,
            signature: decode(signature)?
                .try_into()
                .map_err(|_| LicenseError::Format)?,
        })
    }
}

/// Signed payload (DEC-136: no name, no email, no hash of either).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {
    pub v: u8,
    /// ULID.
    pub lid: String,
    pub kid: String,
    pub edition: Edition,
    pub features: Vec<Feature>,
    pub max_major: u16,
    pub seats: u8,
    /// `YYYY-MM-DD`.
    pub issued: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Personal,
    Studio,
    Beta,
    Edu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Core,
    AiRetouch,
    Batch,
    PresetPack,
}

impl Claims {
    /// The limits of `contracts/license-payload.schema.json` that the types do not express.
    pub(crate) fn matches_schema(&self) -> bool {
        let repeated =
            (1..self.features.len()).any(|i| self.features[..i].contains(&self.features[i]));
        self.v == 1
            && is_ulid(&self.lid)
            && is_key_id(&self.kid)
            && !repeated
            && self.max_major <= 99
            && (1..=50).contains(&self.seats)
            && is_date(&self.issued)
    }
}

/// Crockford base32, 26 characters.
pub(crate) fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'H' | b'J' | b'K' | b'M' | b'N' | b'P'..=b'T' | b'V'..=b'Z'))
}

fn is_key_id(s: &str) -> bool {
    (2..=8).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn is_date(s: &str) -> bool {
    s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

/// Reads a signed payload that must already be in canonical form (RFC 8785).
///
/// # Errors
/// [`LicenseError::Format`] when it is not a `T`, [`LicenseError::NonCanonical`] when its bytes differ
/// from the canonical ones.
pub(crate) fn parse_canonical<T: DeserializeOwned>(payload: &[u8]) -> Result<T, LicenseError> {
    let parsed = serde_json::from_slice(payload).map_err(|_| LicenseError::Format)?;
    let value = serde_json::from_slice(payload).map_err(|_| LicenseError::Format)?;
    if canonicalize(&value)?.as_bytes() == payload {
        Ok(parsed)
    } else {
        Err(LicenseError::NonCanonical)
    }
}
