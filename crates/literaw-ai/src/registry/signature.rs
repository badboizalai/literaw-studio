//! Ed25519 signature of a model lock update (REQ-M02-05, SPEC-M02 Q11).

use ed25519_dalek::{Signature, VerifyingKey};

use crate::runtime::AiError;

/// `[current, backup]` public keys for model locks, separate from the updater and license keys.
// shortcut: no key exists yet, so every update is refused; embed both once Release creates them.
pub const MODELS_PUBKEYS: &[[u8; 32]] = &[];

/// Checks the raw 64-byte `sig` over the exact bytes of the lock file.
pub(super) fn verify(keys: &[[u8; 32]], lock: &[u8], sig: &[u8]) -> Result<(), AiError> {
    let valid = Signature::from_slice(sig).is_ok_and(|sig| {
        keys.iter()
            .filter_map(|key| VerifyingKey::from_bytes(key).ok())
            .any(|key| key.verify_strict(lock, &sig).is_ok())
    });
    if valid {
        Ok(())
    } else {
        Err(AiError::Lock("signature is not valid".to_owned()))
    }
}
