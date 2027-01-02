//! Embedded minisign public keys, chosen by the key id of a signature (plan §2.3).

use base64::{Engine, engine::general_purpose::STANDARD};

use super::{SigLayer, UpdateFailure};

/// Keys in `packaging/updater-pubkeys/` (current, next), in Tauri's base64 form.
// shortcut: empty until T-D03-14 creates the keys, so every signature is rejected; that task
// adds the `include_str!` lines here.
pub const EMBEDDED: &[&str] = &[];

const SIGNATURE_BYTES: usize = 74;
const PUBKEY_BYTES: usize = 42;

/// Key id of a base64 encoded minisign file: 2 bytes algorithm, 8 bytes id, then key or signature.
fn key_id(encoded: &str, len: usize) -> Option<[u8; 8]> {
    let file = String::from_utf8(STANDARD.decode(encoded.trim()).ok()?).ok()?;
    let raw = STANDARD.decode(file.lines().nth(1)?.trim()).ok()?;
    if raw.len() != len {
        return None;
    }
    raw.get(2..10)?.try_into().ok()
}

/// The key among the first two of `keys` (current, next) that made `signature`.
///
/// # Errors
/// `Signature { Minisign }` for an unreadable signature, `Signature { UnknownKey }` when neither
/// key has its id.
pub fn select_key<'a>(signature: &str, keys: &[&'a str]) -> Result<&'a str, UpdateFailure> {
    let fail = |layer| UpdateFailure::Signature { layer };
    let id = key_id(signature, SIGNATURE_BYTES).ok_or_else(|| fail(SigLayer::Minisign))?;
    keys.iter()
        .take(2)
        .copied()
        .find(|key| key_id(key, PUBKEY_BYTES) == Some(id))
        .ok_or_else(|| fail(SigLayer::UnknownKey))
}
