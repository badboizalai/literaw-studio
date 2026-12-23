//! Path normalisation and stable ids (REQ-U02-03, REQ-U02-27). No Unicode
//! normalisation here: NFC and NFD names are different files.

use std::path::Path;

/// The path as stored in the index: no `\\?\` prefix, upper-case drive letter,
/// no trailing separator. Separators are left as they are.
#[must_use]
pub fn normalize(path: &Path) -> String {
    // shortcut: unpaired UTF-16 surrogates become U+FFFD, so two such names
    // could share an id; hash the raw bytes if that ever happens.
    let text = path.to_string_lossy();
    let mut out = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
    };
    if out.as_bytes().get(1) == Some(&b':')
        && let Some(drive) = out.get_mut(..1)
    {
        drive.make_ascii_uppercase();
    }
    while out.len() > 1 && out.ends_with(['\\', '/']) && !out.ends_with(":\\") {
        out.pop();
    }
    out
}

/// `"i"` + 32 hex of blake3(normalised path with `\` separators).
#[must_use]
pub fn image_id(path: &Path) -> String {
    id('i', path)
}

/// `"f"` + 32 hex, built like [`image_id`].
#[must_use]
pub fn folder_id(path: &Path) -> String {
    id('f', path)
}

fn id(prefix: char, path: &Path) -> String {
    let key = normalize(path).replace('/', "\\");
    let hash = blake3::hash(key.as_bytes()).to_hex();
    format!("{prefix}{}", &hash[..32])
}
