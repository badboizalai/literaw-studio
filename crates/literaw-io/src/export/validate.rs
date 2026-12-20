//! Validation of `ExportSettings` (REQ-P12-01): every violation with its JSON Pointer, mapped by
//! the IPC layer to `E_INVALID_ARG` `params: {path, reason}` (DEC-154).

use super::settings::{ColorSpace, Destination, ExportSettings, Format};
use jsonschema::{ValidationError, error::ValidationErrorKind as Kind};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// JSON Pointer into the settings.
    pub path: String,
    pub reason: &'static str,
}

impl Violation {
    fn new(path: impl Into<String>, reason: &'static str) -> Self {
        Self {
            path: path.into(),
            reason,
        }
    }
}

/// Entry point for untrusted JSON: shape and ranges first (from the generated schema), then the
/// rules the schema cannot express.
///
/// # Errors
/// Every [`Violation`] found.
pub fn parse(value: &Value, avif_enabled: bool) -> Result<ExportSettings, Vec<Violation>> {
    check_schema(value)?;
    let settings: ExportSettings =
        serde_json::from_value(value.clone()).map_err(|_| vec![Violation::new("", "type")])?;
    check_rules(&settings, avif_enabled)?;
    Ok(settings)
}

/// Same checks for an already typed value.
///
/// # Errors
/// Every [`Violation`] found.
pub fn validate(s: &ExportSettings, avif_enabled: bool) -> Result<(), Vec<Violation>> {
    let value = serde_json::to_value(s).map_err(|_| vec![Violation::new("", "type")])?;
    parse(&value, avif_enabled).map(drop)
}

fn check_schema(value: &Value) -> Result<(), Vec<Violation>> {
    let schema = schemars::schema_for!(ExportSettings);
    let validator = jsonschema::validator_for(schema.as_value())
        .map_err(|_| vec![Violation::new("", "schema")])?;
    let mut out = Vec::new();
    for error in validator.iter_errors(value) {
        collect(&error, &mut out);
    }
    if out.is_empty() { Ok(()) } else { Err(out) }
}

fn collect(error: &ValidationError<'_>, out: &mut Vec<Violation>) {
    let at = error.instance_path().to_string();
    match error.kind() {
        // Tagged enum: report the errors of the branch whose `kind` matched, not "no branch".
        Kind::OneOfNotValid { context } | Kind::AnyOf { context } => {
            let kind_path = format!("{at}/kind");
            let is_tag = |e: &ValidationError<'_>| {
                e.instance_path().to_string() == kind_path
                    || matches!(e.kind(), Kind::Required { property } if property == "kind")
            };
            match context.iter().find(|branch| !branch.iter().any(is_tag)) {
                Some(branch) => branch.iter().for_each(|e| collect(e, out)),
                None if context.iter().flatten().any(
                    |e| matches!(e.kind(), Kind::Required { property } if property == "kind"),
                ) =>
                {
                    out.push(Violation::new(kind_path, "required"));
                }
                // Unknown tag, or a plain (untagged) enum listed as `oneOf` constants.
                None if context.iter().flatten().any(is_tag) => {
                    out.push(Violation::new(kind_path, "enum"));
                }
                None => out.push(Violation::new(at, "enum")),
            }
        }
        Kind::Required { property } => {
            let name = property.as_str().unwrap_or_default();
            out.push(Violation::new(format!("{at}/{name}"), "required"));
        }
        Kind::AdditionalProperties { unexpected } | Kind::UnevaluatedProperties { unexpected } => {
            out.extend(
                unexpected
                    .iter()
                    .map(|name| Violation::new(format!("{at}/{name}"), "unknown_field")),
            );
        }
        Kind::Minimum { .. }
        | Kind::Maximum { .. }
        | Kind::ExclusiveMinimum { .. }
        | Kind::ExclusiveMaximum { .. } => out.push(Violation::new(at, "range")),
        Kind::MinLength { .. } | Kind::MaxLength { .. } => {
            out.push(Violation::new(at, "length"));
        }
        Kind::Enum { .. } | Kind::Constant { .. } => out.push(Violation::new(at, "enum")),
        _ => out.push(Violation::new(at, "type")),
    }
}

fn check_rules(s: &ExportSettings, avif_enabled: bool) -> Result<(), Vec<Violation>> {
    let mut out = Vec::new();
    if matches!(s.format, Format::Avif { .. }) {
        if !avif_enabled {
            out.push(Violation::new("/format/kind", "avif_disabled"));
        }
        if !matches!(s.color_space, ColorSpace::Srgb | ColorSpace::DisplayP3) {
            out.push(Violation::new("/colorSpace", "avif_color_space"));
        }
    }
    // A subfolder is one path component: nothing may escape the source directory.
    if let Destination::Subfolder { name } = &s.destination
        && (matches!(name.as_str(), "." | "..") || name.contains(['/', '\\', ':', '\0']))
    {
        out.push(Violation::new("/destination/name", "invalid_name"));
    }
    if let Err(reason) = check_template(&s.filename_template) {
        out.push(Violation::new("/filenameTemplate", reason));
    }
    if out.is_empty() { Ok(()) } else { Err(out) }
}

/// Token grammar of `contracts/filename-template.md` §1.
pub(super) fn check_template(template: &str) -> Result<(), &'static str> {
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
            continue;
        }
        let body = tail.strip_prefix('{').ok_or("unbalanced")?;
        let end = body.find(['{', '}']).ok_or("unbalanced")?;
        if !body[end..].starts_with('}') {
            return Err("unbalanced");
        }
        let token = &body[..end];
        let (name, arg) = match token.split_once(':') {
            Some((name, arg)) => (name, Some(arg)),
            None => (token, None),
        };
        let known = match name {
            "original" | "name" | "camera" | "preset" | "rating" => arg.is_none(),
            "date" => true,
            // `000` (width by zeros) or a number, the `{seq:N}` alias.
            "seq" => arg.is_none_or(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit())),
            _ => false,
        };
        if !known {
            return Err("unknown_token");
        }
        rest = &body[end + 1..];
    }
    Ok(())
}
