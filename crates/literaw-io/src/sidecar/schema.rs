//! Sidecar v3 schema constants. The JSON Schema is the SPEC-P13 contract itself, not a copy.

/// v2: CHG-002/004 (face_ref, rating 0..5); v3: CHG-006 (heal, context_id).
pub const SIDECAR_SCHEMA_VERSION: u32 = 3;
/// `contracts/sidecar.schema.json` (Draft 2020-12); `$ref`s `params/2.json`.
pub const SIDECAR_SCHEMA_JSON: &str = include_str!(
    "../../../../specs/features/SPEC-P13-sidecar-history/contracts/sidecar.schema.json"
);
