//! Sidecar schema migrations (SPEC-P13 `contracts/migrations.md`).
//!
//! Migration functions are pure `Value -> Result<Value, MigrateError>` transforms that
//! preserve unknown fields and `ext`.

use serde_json::Value;

/// Failure during a sidecar schema migration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("migrate v{from} at {path}: {reason}")]
pub struct MigrateError {
    pub from: u32,
    pub path: String,
    pub reason: String,
}

/// Migrate legacy `meta.rating == -1` to `meta.rating = 0` + `meta.flag = "reject"` (REQ-P13-35, CHG-004).
///
/// Returns `true` when a `-1` rating was rewritten so the caller can log at `info` level.
pub fn migrate_v1_to_v2_rating(doc: &mut Value) -> bool {
    let Some(meta) = doc.get_mut("meta").and_then(Value::as_object_mut) else {
        return false;
    };
    if meta.get("rating").and_then(Value::as_i64) != Some(-1) {
        return false;
    }
    meta.insert("rating".to_owned(), Value::from(0));
    meta.insert("flag".to_owned(), Value::from("reject"));
    true
}

/// Migrate a v1 sidecar JSON document to v2 (CHG-004 rating migration; CHG-002 extends this).
///
/// # Errors
/// Returns [`MigrateError`] if `doc` is not a JSON object.
pub fn migrate_v1_to_v2(mut doc: Value) -> Result<Value, MigrateError> {
    if !doc.is_object() {
        return Err(MigrateError {
            from: 1,
            path: String::new(),
            reason: "document root must be an object".to_owned(),
        });
    }

    migrate_v1_to_v2_rating(&mut doc);

    if let Some(root) = doc.as_object_mut() {
        root.insert("schema_version".to_owned(), Value::from(2));
        if root.contains_key("$schema") {
            root.insert(
                "$schema".to_owned(),
                Value::from("https://literaw.app/schema/sidecar/2.json"),
            );
        }
    }

    Ok(doc)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::{migrate_v1_to_v2, migrate_v1_to_v2_rating};

    // TC-UNIT-SIDE-024: v1 meta.rating == -1 migrates to rating = 0, flag = "reject".
    #[test]
    fn migrate_v1_rating_minus_one_becomes_zero_and_reject() {
        let v1 = json!({
            "$schema": "https://literaw.app/schema/sidecar/1.json",
            "schema_version": 1,
            "app": { "name": "LiteRAW Studio", "version": "0.1.0" },
            "source": {
                "filename": "IMG_0001.CR3",
                "size": 1024,
                "fast_hash": "b3:00000000000000000000000000000000",
                "kind": "raw"
            },
            "meta": {
                "rating": -1,
                "caption": "blurry",
                "future_meta_field": true
            },
            "ext": { "plugin": 1 }
        });

        let v2 = migrate_v1_to_v2(v1).unwrap();
        assert_eq!(v2["schema_version"], json!(2));
        assert_eq!(
            v2["$schema"],
            json!("https://literaw.app/schema/sidecar/2.json")
        );
        assert_eq!(v2["meta"]["rating"], json!(0));
        assert_eq!(v2["meta"]["flag"], json!("reject"));
        assert_eq!(v2["meta"]["caption"], json!("blurry"));
        assert_eq!(v2["meta"]["future_meta_field"], json!(true));
        assert_eq!(v2["ext"]["plugin"], json!(1));
    }

    // TC-UNIT-SIDE-024: valid ratings 0..=5 and existing flags are left untouched.
    #[test]
    fn migrate_v1_valid_rating_is_preserved() {
        let mut doc = json!({
            "schema_version": 1,
            "meta": { "rating": 4, "flag": "pick" }
        });
        assert!(!migrate_v1_to_v2_rating(&mut doc));
        let v2 = migrate_v1_to_v2(doc).unwrap();
        assert_eq!(v2["meta"]["rating"], json!(4));
        assert_eq!(v2["meta"]["flag"], json!("pick"));
        assert!(v2.get("$schema").is_none());
    }

    // TC-UNIT-SIDE-024: non-object root returns controlled MigrateError.
    #[test]
    fn migrate_v1_rejects_non_object_root() {
        let err = migrate_v1_to_v2(json!([1, 2, 3])).unwrap_err();
        assert_eq!(err.from, 1);
    }
}
