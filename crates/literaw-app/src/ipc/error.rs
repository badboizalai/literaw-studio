//! `ErrorCode` / `IpcError` (REQ-F04-03, REQ-F04-05). Table mirrors `contracts/error-codes.json`.
use literaw_core::error::CoreError;
use literaw_core::raw::RawError;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
    Fatal,
}

macro_rules! error_codes {
    ($($variant:ident = $code:literal, $sev:ident, $rec:literal;)+) => {
        /// Closed set of IPC error codes. Adding one needs vi+en `common.error.*` keys (REQ-F04-05).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
        pub enum ErrorCode {
            $(#[serde(rename = $code)] $variant,)+
        }

        impl ErrorCode {
            pub const ALL: &'static [ErrorCode] = &[$(ErrorCode::$variant,)+];

            /// Wire name, e.g. `E_DECODE_CORRUPT`.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(ErrorCode::$variant => $code,)+ }
            }

            #[must_use]
            pub const fn default_severity(self) -> Severity {
                match self { $(ErrorCode::$variant => Severity::$sev,)+ }
            }

            #[must_use]
            pub const fn recoverable(self) -> bool {
                match self { $(ErrorCode::$variant => $rec,)+ }
            }
        }
    };
}

error_codes! {
    Unknown = "E_UNKNOWN", Error, false;
    Cancelled = "E_CANCELLED", Info, true;
    InvalidArg = "E_INVALID_ARG", Warning, true;
    NotFound = "E_NOT_FOUND", Warning, true;
    Permission = "E_PERMISSION", Error, true;
    DecodeUnsupportedCamera = "E_DECODE_UNSUPPORTED_CAMERA", Warning, true;
    DecodeCorrupt = "E_DECODE_CORRUPT", Warning, true;
    DecodeLimit = "E_DECODE_LIMIT", Warning, true;
    GpuUnavailable = "E_GPU_UNAVAILABLE", Warning, true;
    GpuDeviceLost = "E_GPU_DEVICE_LOST", Warning, true;
    Oom = "E_OOM", Error, true;
    ModelRequired = "E_MODEL_REQUIRED", Info, true;
    ModelIntegrity = "E_MODEL_INTEGRITY", Error, true;
    ModelDownload = "E_MODEL_DOWNLOAD", Warning, true;
    AiFailed = "E_AI_FAILED", Error, true;
    NoFace = "E_NO_FACE", Info, true;
    SidecarNewer = "E_SIDECAR_NEWER", Warning, true;
    SidecarCorrupt = "E_SIDECAR_CORRUPT", Warning, true;
    SidecarLocked = "E_SIDECAR_LOCKED", Warning, true;
    SidecarWrite = "E_SIDECAR_WRITE", Warning, true;
    PresetInvalid = "E_PRESET_INVALID", Warning, true;
    ExportDisk = "E_EXPORT_DISK", Error, true;
    LicenseInvalid = "E_LICENSE_INVALID", Error, true;
    LicenseExpired = "E_LICENSE_EXPIRED", Warning, true;
    UpdateSignature = "E_UPDATE_SIGNATURE", Fatal, false;
    NetworkOff = "E_NETWORK_OFF", Info, true;
    ConsentRequired = "E_CONSENT_REQUIRED", Warning, true;
    InvalidState = "E_INVALID_STATE", Warning, true;
    Timeout = "E_TIMEOUT", Warning, true;
    ApiVersion = "E_API_VERSION", Fatal, false;
}

impl ErrorCode {
    /// `E_DECODE_CORRUPT` -> `common.error.decode_corrupt` (DEC-154); derived, never hand-written.
    #[must_use]
    pub fn message_key(self) -> String {
        format!(
            "common.error.{}",
            self.as_str().trim_start_matches("E_").to_lowercase()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(untagged)]
pub enum ParamValue {
    Str(String),
    Num(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code:?}")]
pub struct IpcError {
    pub code: ErrorCode,
    pub message_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, ParamValue>>,
    pub severity: Severity,
    pub recoverable: bool,
    /// Log/diagnostics only, already scrubbed; the UI must not show it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl IpcError {
    #[must_use]
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            message_key: code.message_key(),
            params: None,
            severity: code.default_severity(),
            recoverable: code.recoverable(),
            detail: None,
        }
    }

    #[must_use]
    pub fn with_param(mut self, key: &str, value: impl Into<ParamValue>) -> Self {
        self.params
            .get_or_insert_with(BTreeMap::new)
            .insert(key.to_owned(), value.into());
        self
    }
}

/// The single `CoreError` -> `IpcError` mapping (plan.md §Lỗi).
impl From<CoreError> for IpcError {
    fn from(e: CoreError) -> Self {
        use std::io::ErrorKind;
        match e {
            CoreError::Cancelled => Self::new(ErrorCode::Cancelled),
            CoreError::Io(io) => Self::new(match io.kind() {
                ErrorKind::PermissionDenied => ErrorCode::Permission,
                ErrorKind::NotFound => ErrorCode::NotFound,
                _ => ErrorCode::Unknown,
            }),
            CoreError::GpuDeviceLost => Self::new(ErrorCode::GpuDeviceLost),
            CoreError::Raw(r) => Self::from(r),
            CoreError::Schema(d) => Self {
                detail: Some(d),
                ..Self::new(ErrorCode::InvalidArg)
            },
            // shortcut: detail not yet redacted, wire SPEC-F06 redact when it lands.
            CoreError::Other(d) => Self {
                detail: Some(d),
                ..Self::new(ErrorCode::Unknown)
            },
        }
    }
}

/// `RawError` -> code table (REQ-P01-09). One variant, one code.
impl From<RawError> for IpcError {
    fn from(e: RawError) -> Self {
        match e {
            RawError::NotFound => Self::new(ErrorCode::NotFound),
            RawError::Permission => Self::new(ErrorCode::Permission),
            RawError::Io { .. } => Self::new(ErrorCode::DecodeCorrupt).with_param("io", "true"),
            RawError::NotRaw { detected } => Self::new(ErrorCode::DecodeUnsupportedCamera)
                .with_param("detected", format!("{detected:?}").as_str()),
            RawError::Unsupported {
                make,
                model,
                reason,
            } => Self::new(ErrorCode::DecodeUnsupportedCamera)
                .with_param("make", make.as_str())
                .with_param("model", model.as_str())
                .with_param("reason", reason),
            RawError::Corrupt { reason, .. } => {
                Self::new(ErrorCode::DecodeCorrupt).with_param("reason", reason)
            }
            RawError::Truncated => {
                Self::new(ErrorCode::DecodeCorrupt).with_param("reason", "truncated")
            }
            RawError::Limit { kind } => Self::new(ErrorCode::DecodeLimit).with_param("kind", kind),
            RawError::Oom => Self::new(ErrorCode::Oom),
            RawError::Cancelled => Self::new(ErrorCode::Cancelled),
            RawError::Internal { code } => {
                Self::new(ErrorCode::Unknown).with_param("code", f64::from(code))
            }
        }
    }
}

impl From<&str> for ParamValue {
    fn from(s: &str) -> Self {
        Self::Str(s.to_owned())
    }
}

impl From<f64> for ParamValue {
    fn from(n: f64) -> Self {
        Self::Num(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use literaw_core::raw::FileKind;
    use std::collections::BTreeSet;

    // TC-UNIT-IPC-001 (partial): messageKey matches regex shape for every code.
    #[test]
    fn message_key_shape() {
        for c in ErrorCode::ALL {
            let k = c.message_key();
            let tail = k.strip_prefix("common.error.").expect("prefix");
            assert!(
                !tail.is_empty()
                    && tail
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{k}"
            );
        }
        assert_eq!(
            ErrorCode::DecodeCorrupt.message_key(),
            "common.error.decode_corrupt"
        );
    }

    // TC-UNIT-IPC-004 (Rust side): ALL equals error-codes.json, incl. key/severity/recoverable.
    #[test]
    fn all_matches_error_codes_json() {
        let json: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../specs/features/SPEC-F04-typed-ipc/contracts/error-codes.json"
        ))
        .expect("valid json");
        let rows = json["codes"].as_array().expect("codes");
        assert_eq!(rows.len(), ErrorCode::ALL.len());
        let names: BTreeSet<_> = ErrorCode::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(names.len(), ErrorCode::ALL.len(), "duplicate code");
        for r in rows {
            let c = *ErrorCode::ALL
                .iter()
                .find(|c| c.as_str() == r["code"])
                .expect("code in enum");
            assert_eq!(c.message_key(), r["messageKey"].as_str().expect("key"));
            assert_eq!(
                serde_json::to_value(c.default_severity()).expect("ser"),
                r["severity"]
            );
            assert_eq!(c.recoverable(), r["recoverable"].as_bool().expect("bool"));
        }
    }

    // TC-UNIT-IPC-001: every CoreError variant -> right code, valid messageKey.
    #[test]
    fn core_error_mapping() {
        use std::io::{Error, ErrorKind};
        let cases = [
            (CoreError::Cancelled, ErrorCode::Cancelled),
            (
                CoreError::Io(Error::from(ErrorKind::PermissionDenied)),
                ErrorCode::Permission,
            ),
            (
                CoreError::Io(Error::from(ErrorKind::NotFound)),
                ErrorCode::NotFound,
            ),
            (
                CoreError::Io(Error::from(ErrorKind::Other)),
                ErrorCode::Unknown,
            ),
            (CoreError::GpuDeviceLost, ErrorCode::GpuDeviceLost),
            (
                CoreError::Raw(RawError::Unsupported {
                    make: "a".into(),
                    model: "b".into(),
                    reason: "r",
                }),
                ErrorCode::DecodeUnsupportedCamera,
            ),
            (
                CoreError::Raw(RawError::Truncated),
                ErrorCode::DecodeCorrupt,
            ),
            (
                CoreError::Raw(RawError::Limit { kind: "pixels" }),
                ErrorCode::DecodeLimit,
            ),
            (CoreError::Schema("x".into()), ErrorCode::InvalidArg),
            (CoreError::Other("x".into()), ErrorCode::Unknown),
        ];
        for (e, code) in cases {
            let ipc = IpcError::from(e);
            assert_eq!(ipc.code, code);
            assert_eq!(ipc.message_key, code.message_key());
            assert!(
                ipc.message_key
                    .strip_prefix("common.error.")
                    .is_some_and(|t| !t.is_empty()
                        && t.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
            );
        }
    }

    // TC-UNIT-RAW-004: every RawError variant -> exactly one code; key present in vi + en.
    #[test]
    fn raw_error_mapping() {
        use std::io::ErrorKind;
        let cases = [
            (RawError::NotFound, ErrorCode::NotFound),
            (RawError::Permission, ErrorCode::Permission),
            (
                RawError::Io {
                    kind: ErrorKind::BrokenPipe,
                },
                ErrorCode::DecodeCorrupt,
            ),
            (
                RawError::NotRaw {
                    detected: FileKind::Jpeg,
                },
                ErrorCode::DecodeUnsupportedCamera,
            ),
            (
                RawError::Unsupported {
                    make: "a".into(),
                    model: "b".into(),
                    reason: "r",
                },
                ErrorCode::DecodeUnsupportedCamera,
            ),
            (
                RawError::Corrupt {
                    reason: "hdr",
                    partial: true,
                },
                ErrorCode::DecodeCorrupt,
            ),
            (RawError::Truncated, ErrorCode::DecodeCorrupt),
            (RawError::Limit { kind: "time" }, ErrorCode::DecodeLimit),
            (RawError::Oom, ErrorCode::Oom),
            (RawError::Cancelled, ErrorCode::Cancelled),
            (RawError::Internal { code: -3 }, ErrorCode::Unknown),
        ];
        let locales: Vec<serde_json::Value> = [
            include_str!("../../../../locales/vi.json"),
            include_str!("../../../../locales/en.json"),
        ]
        .iter()
        .map(|t| serde_json::from_str(t).expect("valid locale json"))
        .collect();
        for (e, code) in cases {
            let ipc = IpcError::from(CoreError::from(e));
            assert_eq!(ipc.code, code);
            let leaf = ipc
                .message_key
                .strip_prefix("common.error.")
                .expect("prefix");
            for l in &locales {
                assert!(
                    l["common"]["error"][leaf].is_string(),
                    "missing locale key {}",
                    ipc.message_key
                );
            }
        }
    }

    #[test]
    fn ipc_error_serializes_camel_case() {
        let v = serde_json::to_value(IpcError::new(ErrorCode::NotFound).with_param("what", "x"))
            .expect("ser");
        assert_eq!(v["code"], "E_NOT_FOUND");
        assert_eq!(v["messageKey"], "common.error.not_found");
        assert_eq!(v["params"]["what"], "x");
    }
}
