//! Canonical JSON (RFC 8785) for the subset signed payloads use: objects, arrays, strings, integers.

use crate::LicenseError;
use serde_json::Value;

/// Largest integer RFC 8785 writes exactly (IEEE 754 double).
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// The canonical text of `value`.
///
/// # Errors
/// [`LicenseError::Format`] for a fraction, an integer beyond 2^53 - 1, a boolean or `null`:
/// no signed payload has them.
pub fn canonicalize(value: &Value) -> Result<String, LicenseError> {
    let mut out = String::new();
    write(value, &mut out)?;
    Ok(out)
}

fn write(value: &Value, out: &mut String) -> Result<(), LicenseError> {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            // RFC 8785 §3.2.3 orders names by UTF-16 code unit, not by UTF-8 byte.
            entries.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, (name, item)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(name, out);
                out.push(':');
                write(item, out)?;
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out)?;
            }
            out.push(']');
        }
        Value::String(s) => write_string(s, out),
        Value::Number(n) => {
            let n = n
                .as_i64()
                .filter(|n| n.unsigned_abs() <= MAX_SAFE_INTEGER)
                .ok_or(LicenseError::Format)?;
            out.push_str(&n.to_string());
        }
        Value::Null | Value::Bool(_) => return Err(LicenseError::Format),
    }
    Ok(())
}

/// serde_json escapes strings exactly as RFC 8785 §3.2.2.2 asks; the test below pins that.
fn write_string(s: &str, out: &mut String) {
    out.push_str(&Value::from(s).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // TC-UNIT-LIC-004: RFC 8785 ordering, escapes and integers.
    #[test]
    fn writes_rfc_8785_text() {
        // U+1F600 is above U+FB33 in UTF-8 but below it in UTF-16.
        let value = json!({
            "\u{fb33}": 1, "\u{1f600}": 2, "b": [], "a": {"z": -3, "B": "x"},
            "\r": "\u{8}\t\n\u{c}\r\"\\/\u{1}\u{1f}\u{7f}\u{20ac}",
        });
        assert_eq!(
            canonicalize(&value).unwrap(),
            "{\"\\r\":\"\\b\\t\\n\\f\\r\\\"\\\\/\\u0001\\u001f\u{7f}\u{20ac}\",\
             \"a\":{\"B\":\"x\",\"z\":-3},\"b\":[],\"\u{1f600}\":2,\"\u{fb33}\":1}"
        );
    }

    // TC-UNIT-LIC-004: values outside the payload subset.
    #[test]
    fn rejects_values_no_payload_has() {
        assert!(canonicalize(&json!(MAX_SAFE_INTEGER)).is_ok());
        for value in [
            json!(1.0),
            json!(MAX_SAFE_INTEGER + 1),
            json!(u64::MAX),
            json!([true]),
            json!({"a": null}),
        ] {
            assert_eq!(canonicalize(&value), Err(LicenseError::Format), "{value}");
        }
    }
}
