//! `machine_hash`, activation token and the offline request/response codes
//! (SPEC-D04, DEC-138, DEC-139, plan §2.5).

use crate::{Claims, KeyRing, LicenseError, LicenseText, format::parse_canonical};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RFC4648: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// HMAC-SHA256 (RFC 2104) of `msg`.
fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut block = [0; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = Sha256::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(msg)
        .finalize();
    Sha256::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Bytes as bits, most significant first.
fn bits(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |i| byte >> i & 1))
        .collect()
}

/// Bits as numbers of `width` bits, most significant first; the last one is padded with zeros.
fn pack(bits: &[u8], width: usize) -> Vec<u8> {
    bits.chunks(width)
        .map(|c| c.iter().fold(0, |n, bit| n << 1 | bit) << (width - c.len()))
        .collect()
}

/// The five bits each symbol of `text` stands for.
fn symbol_bits(
    text: impl Iterator<Item = u8>,
    alphabet: &[u8; 32],
) -> Result<Vec<u8>, LicenseError> {
    let mut out = Vec::new();
    for symbol in text {
        let value = (0_u8..)
            .zip(alphabet)
            .find_map(|(value, &s)| (s == symbol).then_some(value))
            .ok_or(LicenseError::Format)?;
        out.extend((0..5).rev().map(|i| value >> i & 1));
    }
    Ok(out)
}

fn symbols(bits: &[u8], alphabet: &[u8; 32]) -> String {
    pack(bits, 5)
        .into_iter()
        .map(|value| char::from(alphabet[usize::from(value)]))
        .collect()
}

/// `prefix` followed by the Crockford symbols of `bits` in groups of five.
fn grouped(prefix: &str, bits: &[u8]) -> String {
    let mut out = prefix.to_owned();
    for (i, symbol) in symbols(bits, CROCKFORD).chars().enumerate() {
        if i % 5 == 0 {
            out.push('-');
        }
        out.push(symbol);
    }
    out
}

/// RFC 4648 base32 (26 characters) of HMAC-SHA256 over the lowercase `MachineGuid`,
/// keyed by license, so two licenses never share a value (REQ-D04-11).
#[must_use]
pub fn machine_hash(lid: &str, machine_guid: &str) -> String {
    let mac = hmac_sha256(
        format!("literaw-act-v1{lid}").as_bytes(),
        machine_guid.to_ascii_lowercase().as_bytes(),
    );
    symbols(&bits(&mac)[..130], RFC4648)
}

/// Payload of an activation token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivationClaims {
    pub v: u8,
    pub lid: String,
    /// [`machine_hash`] of the activated machine.
    pub mh: String,
    pub akid: String,
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub iat: String,
}

/// A `<prefix>.<payload>.<sig>` envelope, read with the rules of a license.
pub(crate) fn envelope(prefix: &str, text: &str) -> Result<LicenseText, LicenseError> {
    let rest = text
        .trim()
        .strip_prefix(prefix)
        .ok_or(LicenseError::Format)?;
    LicenseText::parse(&format!("LRL1.{rest}"))
}

pub(crate) fn is_datetime(s: &str) -> bool {
    s.len() == 20
        && s.bytes()
            .zip(*b"0000-00-00T00:00:00Z")
            .all(|(b, shape)| match shape {
                b'0' => b.is_ascii_digit(),
                _ => b == shape,
            })
}

/// Checks the token `LRT1.<payload>.<sig>` against the activation keys, the license and this machine.
///
/// # Errors
/// As [`crate::verify`]; [`LicenseError::Signature`] also for a genuine token of another license or
/// machine. A caller ignores a refused token: the license stays valid (REQ-D04-16).
pub fn verify_token(
    token: &str,
    keys: &KeyRing,
    license: &Claims,
    mh: &str,
) -> Result<ActivationClaims, LicenseError> {
    let token = envelope("LRT1.", token)?;
    let claims: ActivationClaims = parse_canonical(&token.payload)?;
    if claims.v != 1 || !is_datetime(&claims.iat) {
        return Err(LicenseError::Format);
    }
    keys.check(&claims.akid, &token.payload, &token.signature)?;
    if claims.lid != license.lid || claims.mh != mh {
        return Err(LicenseError::Signature);
    }
    Ok(claims)
}

/// Data bits of `LRQ1`: `lid` 128, `mh` 130, `nonce` 64, `app_major` 8.
const DATA_BITS: usize = 330;

/// CRC-16/CCITT-FALSE of the data bits followed by six zero bits.
fn crc_bits(data: &[u8]) -> Vec<u8> {
    let crc = pack(data, 8).into_iter().fold(0xffff_u16, |crc, byte| {
        (0..8).fold(crc ^ u16::from(byte) << 8, |crc, _| {
            (crc << 1) ^ if crc & 0x8000 == 0 { 0 } else { 0x1021 }
        })
    });
    bits(&crc.to_be_bytes())
}

/// What a machine without a network sends to support (REQ-D04-14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineRequest {
    /// The ULID as 16 bytes.
    pub lid_bytes: [u8; 16],
    /// [`machine_hash`], 26 characters.
    pub mh: String,
    pub nonce: [u8; 8],
    pub app_major: u8,
}

impl OfflineRequest {
    /// The 88-character `LRQ1-…` code.
    ///
    /// # Errors
    /// [`LicenseError::Format`] when `mh` is not 26 RFC 4648 characters.
    pub fn encode(&self) -> Result<String, LicenseError> {
        if self.mh.len() != 26 {
            return Err(LicenseError::Format);
        }
        let mut data = bits(&self.lid_bytes);
        data.extend(symbol_bits(self.mh.bytes(), RFC4648)?);
        data.extend(bits(&self.nonce));
        data.extend(bits(&[self.app_major]));
        let crc = crc_bits(&data);
        data.extend(crc);
        Ok(grouped("LRQ1", &data))
    }

    /// Reads a canonical `LRQ1-…` code; only surrounding whitespace is ignored.
    ///
    /// # Errors
    /// [`LicenseError::Format`] for a wrong length, prefix, grouping, alphabet, pad bit or CRC.
    pub fn decode(code: &str) -> Result<Self, LicenseError> {
        let code = code.trim();
        let groups = code.strip_prefix("LRQ1-").ok_or(LicenseError::Format)?;
        if code.len() != 88 || groups.split('-').any(|g| g.len() != 5) {
            return Err(LicenseError::Format);
        }
        let all = symbol_bits(groups.bytes().filter(|&b| b != b'-'), CROCKFORD)?;
        // 14 groups of five symbols: 350 bits, the last four are padding.
        let (data, rest) = all.split_at(DATA_BITS);
        if rest[..16] != crc_bits(data) || rest[16..] != [0; 4] {
            return Err(LicenseError::Format);
        }
        Ok(Self {
            lid_bytes: pack(&data[..128], 8)
                .try_into()
                .map_err(|_| LicenseError::Format)?,
            mh: symbols(&data[128..258], RFC4648),
            nonce: pack(&data[258..322], 8)
                .try_into()
                .map_err(|_| LicenseError::Format)?,
            app_major: pack(&data[322..], 8)[0],
        })
    }
}

/// `LRA1-…`: the text of an `LRT1` token in grouped Crockford base32.
#[must_use]
pub fn encode_offline_response(token: &str) -> String {
    grouped("LRA1", &bits(token.as_bytes()))
}

/// The token in a pasted `LRA1-…` code; whitespace and hyphens may be added or lost.
/// The caller still has to [`verify_token`] it.
///
/// # Errors
/// [`LicenseError::Format`] when it is not a well-formed response.
pub fn decode_offline_response(code: &str) -> Result<String, LicenseError> {
    let code: String = code.split_whitespace().collect();
    let body = code.strip_prefix("LRA1").ok_or(LicenseError::Format)?;
    let mut data = symbol_bits(body.bytes().filter(|&b| b != b'-'), CROCKFORD)?;
    let pad = data.split_off(data.len() / 8 * 8);
    // A whole spare symbol or a set pad bit means the code was changed.
    if pad.len() >= 5 || pad.contains(&1) {
        return Err(LicenseError::Format);
    }
    String::from_utf8(pack(&data, 8))
        .ok()
        // Extra `0` symbols decode to NUL bytes, which no token holds.
        .filter(|token| token.starts_with("LRT1.") && token.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(LicenseError::Format)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-LIC-008: RFC 4231 cases 2 and 6 (a key longer than the block).
    #[test]
    fn hmac_matches_rfc_4231() {
        let hex = |mac: [u8; 32]| mac.map(|b| format!("{b:02x}")).concat();
        assert_eq!(
            hex(hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    // TC-UNIT-LIC-009: the CRC-16/CCITT-FALSE check value.
    #[test]
    fn crc_is_ccitt_false() {
        assert_eq!(
            crc_bits(&bits(b"123456789")),
            bits(&0x29b1_u16.to_be_bytes())
        );
    }
}
