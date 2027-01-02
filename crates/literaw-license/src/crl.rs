//! The signed revocation list `LRC1.<payload>.<sig>` (DEC-140, plan §2.6).

use crate::{
    KeyRing, LicenseError,
    activation::{envelope, is_datetime},
    format::{is_ulid, parse_canonical},
};
use serde::Deserialize;
use std::collections::BTreeSet;

/// Revoked licenses, as signed by the issuer.
#[derive(Debug)]
pub struct Crl {
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub issued: String,
    pub lids: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    v: u8,
    kid: String,
    issued: String,
    lids: Vec<String>,
}

/// Checks schema, canonical form and the issuer signature of a revocation list.
///
/// # Errors
/// The [`LicenseError`] of the first check that fails; a refused list revokes nothing.
pub fn verify_crl(signed: &str, issuer: &KeyRing) -> Result<Crl, LicenseError> {
    let signed = envelope("LRC1.", signed)?;
    let payload: Payload = parse_canonical(&signed.payload)?;
    let count = payload.lids.len();
    if payload.v != 1
        || !is_datetime(&payload.issued)
        || count > 100_000
        || !payload.lids.iter().all(|lid| is_ulid(lid))
    {
        return Err(LicenseError::Format);
    }
    let lids: BTreeSet<_> = payload.lids.into_iter().collect();
    if lids.len() != count {
        return Err(LicenseError::Format);
    }
    issuer.check(&payload.kid, &signed.payload, &signed.signature)?;
    Ok(Crl {
        issued: payload.issued,
        lids,
    })
}
