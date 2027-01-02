//! Built-in public keys and license verification (REQ-D04-02).

use crate::{Claims, LicenseError, LicenseText, format::parse_canonical};
use ed25519_dalek::{Signature, VerifyingKey};

type Keys = &'static [(&'static str, [u8; 32])];

/// Release gate: `k1` and the backup `k2` come from the key ceremony (plan §5). Until their `.pub`
/// files are committed a release build knows no key and accepts no license.
const ISSUER_KEYS: Keys = &[
    #[cfg(feature = "test-keys")]
    ("kt", public_key(include_str!("../keys/kt.pub"))),
];

/// Same gate for `a1` and the backup `a2`.
const ACTIVATION_KEYS: Keys = &[
    #[cfg(feature = "test-keys")]
    ("at", public_key(include_str!("../keys/at.pub"))),
];

/// Public keys by `kid`.
#[derive(Debug)]
pub struct KeyRing {
    keys: Keys,
}

impl KeyRing {
    /// Issuer keys embedded at build time, plus `kt` with the `test-keys` feature.
    #[must_use]
    pub fn issuer_builtin() -> Self {
        Self { keys: ISSUER_KEYS }
    }

    /// Activation keys embedded at build time, plus `at` with the `test-keys` feature.
    #[must_use]
    pub fn activation_builtin() -> Self {
        Self {
            keys: ACTIVATION_KEYS,
        }
    }

    /// Checks `signature` over `message` with the key `kid`.
    ///
    /// # Errors
    /// [`LicenseError::UnknownKey`] or [`LicenseError::Signature`].
    pub(crate) fn check(
        &self,
        kid: &str,
        message: &[u8],
        signature: &[u8; 64],
    ) -> Result<(), LicenseError> {
        let (_, key) = self
            .keys
            .iter()
            .find(|(name, _)| *name == kid)
            .ok_or(LicenseError::UnknownKey)?;
        VerifyingKey::from_bytes(key)
            .and_then(|key| key.verify_strict(message, &Signature::from_bytes(signature)))
            .map_err(|_| LicenseError::Signature)
    }
}

/// Checks schema, canonical form, key, signature (`verify_strict`) and `max_major >= app_major`.
///
/// # Errors
/// The [`LicenseError`] of the first check that fails.
pub fn verify(text: &LicenseText, keys: &KeyRing, app_major: u16) -> Result<Claims, LicenseError> {
    let claims: Claims = parse_canonical(&text.payload)?;
    if !claims.matches_schema() {
        return Err(LicenseError::Format);
    }
    keys.check(&claims.kid, &text.payload, &text.signature)?;
    if claims.max_major < app_major {
        return Err(LicenseError::WrongMajor);
    }
    Ok(claims)
}

/// A `keys/*.pub` file: 64 hex digits and a line end. A malformed file fails the build.
#[cfg_attr(
    not(feature = "test-keys"),
    expect(dead_code, reason = "no release key exists yet")
)]
const fn public_key(file: &str) -> [u8; 32] {
    const fn digit(b: u8) -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            _ => panic!("a public key file holds lowercase hex"),
        }
    }
    let hex = file.trim_ascii().as_bytes();
    assert!(hex.len() == 64, "a public key is 32 bytes");
    let mut key = [0; 32];
    let mut i = 0;
    while i < 32 {
        key[i] = digit(hex[2 * i]) << 4 | digit(hex[2 * i + 1]);
        i += 1;
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-LIC-002: every embedded key is a usable point, and the two rings share none (DEC-139).
    #[test]
    fn embedded_keys_are_valid_and_separate() {
        for (kid, key) in ISSUER_KEYS.iter().chain(ACTIVATION_KEYS) {
            assert!(!VerifyingKey::from_bytes(key).unwrap().is_weak(), "{kid}");
        }
        for (kid, key) in ISSUER_KEYS {
            assert!(
                ACTIVATION_KEYS.iter().all(|(k, b)| k != kid && b != key),
                "{kid}"
            );
        }
    }
}
