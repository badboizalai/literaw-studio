//! Pure `Value -> Result<Value, MigrateError>` sidecar migrations (SPEC-P13 `contracts/migrations.md`).
//!
//! No I/O, no clock, no randomness, and no dependency on current typed structs.

use serde_json::{Map, Value, json};

use super::{SIDECAR_SCHEMA_VERSION, SidecarError};

const SCHEMA_V2_URL: &str = "https://literaw.app/schema/sidecar/2.json";
const SCHEMA_V3_URL: &str = "https://literaw.app/schema/sidecar/3.json";

/// Fields inside `retouch.layers[*].params` that stay floating-point (angles, coordinates,
/// kernel radii, stroke flow — REQ-P13-37).
const RETOUCH_FLOAT_EXEMPT: &[&str] = &[
    "angle",
    "x",
    "y",
    "x0",
    "y0",
    "x1",
    "y1",
    "fs_radius",
    "radius",
    "flow_pct",
    "grid_w",
    "grid_h",
];

/// Pure step migrating a sidecar JSON document from version `N` to `N + 1`.
pub type MigrateFn = fn(Value) -> Result<Value, MigrateError>;

/// Ordered migration chain from v1 to [`SIDECAR_SCHEMA_VERSION`].
pub static MIGRATIONS: &[(u32, MigrateFn)] = &[(1, migrate_v1_to_v2), (2, migrate_v2_to_v3)];

/// Error returned when a migration step encounters invalid structure in the source document.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("migration v{from} failed at {path}: {reason}")]
pub struct MigrateError {
    pub from: u32,
    pub path: String,
    pub reason: String,
}

fn err(from: u32, path: impl Into<String>, reason: impl Into<String>) -> MigrateError {
    MigrateError {
        from,
        path: path.into(),
        reason: reason.into(),
    }
}

/// Outcome of comparing a sidecar's `schema_version` against the app's supported maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionDisposition {
    /// Matches `max_supported`; no migration needed.
    Current,
    /// Older than `max_supported`; migrate in memory before use (REQ-P13-05).
    NeedsMigration { from: u32 },
    /// Newer than `max_supported`; open read-only and never overwrite (REQ-P13-06).
    ReadOnlyNewer { version: u32 },
}

/// Classifies `schema_version` against `max_supported` (REQ-P13-05, REQ-P13-06).
///
/// # Errors
/// Returns [`SidecarError::Corrupt`] if `schema_version` is missing or not a positive `u32`.
pub fn classify_version(
    doc: &Value,
    max_supported: u32,
) -> Result<VersionDisposition, SidecarError> {
    let version = doc
        .get("schema_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v >= 1)
        .ok_or(SidecarError::Corrupt("schema_version"))?;
    Ok(match version.cmp(&max_supported) {
        std::cmp::Ordering::Equal => VersionDisposition::Current,
        std::cmp::Ordering::Less => VersionDisposition::NeedsMigration { from: version },
        std::cmp::Ordering::Greater => VersionDisposition::ReadOnlyNewer { version },
    })
}

/// Validates `schema_version` against `max_supported` (REQ-P13-06).
///
/// # Errors
/// Returns [`SidecarError::Corrupt`] if `schema_version` is missing or not a positive `u32`,
/// or [`SidecarError::Newer`] if it exceeds `max_supported`.
pub fn check_max_version(doc: &Value, max_supported: u32) -> Result<u32, SidecarError> {
    match classify_version(doc, max_supported)? {
        VersionDisposition::Current => Ok(max_supported),
        VersionDisposition::NeedsMigration { from } => Ok(from),
        VersionDisposition::ReadOnlyNewer { version } => Err(SidecarError::Newer(version)),
    }
}

/// Migrates `doc` up to [`SIDECAR_SCHEMA_VERSION`], returning `(doc, migrated_from)`.
///
/// # Errors
/// Returns [`MigrateError`] if the document is not an object, `schema_version` is invalid or
/// newer than [`SIDECAR_SCHEMA_VERSION`], a migration step is missing, or a step fails.
pub fn migrate_to_current(doc: Value) -> Result<(Value, Option<u32>), MigrateError> {
    migrate_to_version(doc, SIDECAR_SCHEMA_VERSION)
}

/// Migrates `doc` up to `target` using [`MIGRATIONS`], returning `(doc, migrated_from)`.
///
/// # Errors
/// Returns [`MigrateError`] if the document is not an object, `schema_version` is invalid or
/// newer than `target`, a migration step is missing, or a step fails.
pub fn migrate_to_version(doc: Value, target: u32) -> Result<(Value, Option<u32>), MigrateError> {
    migrate_with_chain(doc, target, MIGRATIONS)
}

/// Migrates `doc` up to `target` using an explicit ordered `chain` of `(from, step)` functions.
///
/// # Errors
/// Returns [`MigrateError`] if the document is not an object, `schema_version` is invalid or
/// newer than `target`, a migration step is missing, or a step fails.
pub fn migrate_with_chain(
    mut doc: Value,
    target: u32,
    chain: &[(u32, MigrateFn)],
) -> Result<(Value, Option<u32>), MigrateError> {
    if !doc.is_object() {
        return Err(err(0, "", "document root must be an object"));
    }
    let start = doc
        .get("schema_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v >= 1)
        .ok_or_else(|| err(0, "/schema_version", "expected positive integer"))?;
    if start > target {
        return Err(err(
            start,
            "/schema_version",
            format!("schema version {start} is newer than supported {target}"),
        ));
    }
    if start == target {
        return Ok((doc, None));
    }

    let mut cur = start;
    while cur < target {
        let (_, step) = chain
            .iter()
            .find(|(from, _)| *from == cur)
            .ok_or_else(|| err(cur, "/schema_version", "missing migration step"))?;
        doc = step(doc)?;
        cur += 1;
    }
    Ok((doc, Some(start)))
}

/// Migrates a v1 sidecar to v2 (CHG-002/004; REQ-P13-34, REQ-P13-35).
///
/// - Moves `ai.face_index = k` to sibling `face_ref = { faceId: "legacy:k", bboxNorm: null }` (DEC-151).
/// - Renames `task: "face_parsing"` → `"face_parts"`, `classes: "skin"` → `"face_skin"`,
///   and adds `capability: "full"` when absent.
/// - Converts `meta.rating = -1` to `rating = 0` and `flag = "reject"` (logs `info`).
/// - Applies the same transform to `snapshots[*].state.{masks,retouch}` and `history.entries[*].patch`
///   (dropping entries that cannot be transformed cleanly with `warn`).
/// - Leaves `params` and unknown fields untouched.
///
/// # Errors
/// Returns [`MigrateError`] if the root or structural sections (`meta`, `masks`, `retouch`,
/// `snapshots`) have invalid types or an invalid `ai.face_index`.
pub fn migrate_v1_to_v2(mut doc: Value) -> Result<Value, MigrateError> {
    let root = doc
        .as_object_mut()
        .ok_or_else(|| err(1, "", "document root must be an object"))?;

    if let Some(meta) = root.get_mut("meta")
        && !meta.is_null()
    {
        let meta_obj = meta
            .as_object_mut()
            .ok_or_else(|| err(1, "/meta", "expected object"))?;
        if meta_obj.get("rating").and_then(Value::as_i64) == Some(-1) {
            meta_obj.insert("rating".to_owned(), Value::from(0));
            meta_obj.insert("flag".to_owned(), Value::from("reject"));
            tracing::info!(
                path = "/meta/rating",
                "migrated legacy rating -1 to 0 with flag=reject"
            );
        }
    }

    if let Some(masks) = root.get_mut("masks") {
        migrate_owner_array_v1(masks, "/masks")?;
    }
    if let Some(retouch) = root.get_mut("retouch") {
        migrate_retouch_v1(retouch, "/retouch")?;
    }
    migrate_snapshots_v1(root.get_mut("snapshots"))?;
    migrate_history(root, 1, migrate_patch_op_v1);

    root.insert("schema_version".to_owned(), Value::from(2));
    if root.contains_key("$schema") {
        root.insert("$schema".to_owned(), Value::from(SCHEMA_V2_URL));
    }
    Ok(doc)
}

/// Migrates a v2 sidecar to v3 (CHG-006; REQ-P13-38).
///
/// - Adds empty `heal: { ops: [] }` when absent or null.
/// - Sets `meta.context_id = null` when absent.
/// - Rounds floating-point retouch layer parameters to integers
///   (scaling legacy normalized floats by 100; preserving angles/coordinates/grid sizes).
/// - Applies the retouch transform to `snapshots[*].state.retouch` and `history.entries[*].patch`.
///
/// # Errors
/// Returns [`MigrateError`] if the root or structural sections (`meta`, `retouch`, `snapshots`)
/// have invalid types.
pub fn migrate_v2_to_v3(mut doc: Value) -> Result<Value, MigrateError> {
    let root = doc
        .as_object_mut()
        .ok_or_else(|| err(2, "", "document root must be an object"))?;

    if root.get("heal").is_none_or(Value::is_null) {
        root.insert("heal".to_owned(), json!({ "ops": [] }));
    }

    match root.get_mut("meta") {
        None | Some(Value::Null) => {
            root.insert("meta".to_owned(), json!({ "context_id": null }));
        }
        Some(Value::Object(meta)) => {
            meta.entry("context_id".to_owned()).or_insert(Value::Null);
        }
        Some(_) => return Err(err(2, "/meta", "expected object")),
    }

    if let Some(retouch) = root.get_mut("retouch") {
        migrate_retouch_v2(retouch, "/retouch")?;
    }
    migrate_snapshots_v2(root.get_mut("snapshots"))?;
    migrate_history(root, 2, migrate_patch_op_v2);

    root.insert("schema_version".to_owned(), Value::from(3));
    if root.contains_key("$schema") {
        root.insert("$schema".to_owned(), Value::from(SCHEMA_V3_URL));
    }
    Ok(doc)
}

fn legacy_face_ref(k: u64) -> Value {
    json!({ "faceId": format!("legacy:{k}"), "bboxNorm": null })
}

fn value_to_legacy_face_ref(v: &Value) -> Result<Value, &'static str> {
    v.as_u64()
        .map(legacy_face_ref)
        .ok_or("face_index must be a non-negative integer")
}

fn rewrite_classes_v1(classes: &mut Value) {
    if let Some(arr) = classes.as_array_mut() {
        for item in arr {
            if item.as_str() == Some("skin") {
                *item = Value::from("face_skin");
            }
        }
    }
}

fn migrate_owner_array_v1(val: &mut Value, path: &str) -> Result<(), MigrateError> {
    if val.is_null() {
        return Ok(());
    }
    let arr = val
        .as_array_mut()
        .ok_or_else(|| err(1, path, "expected array"))?;
    for (i, owner) in arr.iter_mut().enumerate() {
        migrate_ai_owner_v1(owner, &format!("{path}/{i}"))?;
    }
    Ok(())
}

fn migrate_retouch_v1(val: &mut Value, path: &str) -> Result<(), MigrateError> {
    if val.is_null() {
        return Ok(());
    }
    let obj = val
        .as_object_mut()
        .ok_or_else(|| err(1, path, "expected object"))?;
    if let Some(layers) = obj.get_mut("layers") {
        migrate_owner_array_v1(layers, &format!("{path}/layers"))?;
    }
    Ok(())
}

fn migrate_ai_owner_v1(owner: &mut Value, path: &str) -> Result<(), MigrateError> {
    let owner_obj = owner
        .as_object_mut()
        .ok_or_else(|| err(1, path, "expected object"))?;
    let Some(ai_val) = owner_obj.get_mut("ai") else {
        return Ok(());
    };
    if ai_val.is_null() {
        return Ok(());
    }
    let ai = ai_val
        .as_object_mut()
        .ok_or_else(|| err(1, format!("{path}/ai"), "expected object"))?;

    let face_index = ai.remove("face_index");
    let was_face_parsing = ai.get("task").and_then(Value::as_str) == Some("face_parsing");
    if was_face_parsing {
        ai.insert("task".to_owned(), Value::from("face_parts"));
    }
    let task = ai.get("task").and_then(Value::as_str).map(str::to_owned);
    let is_face_parts = task.as_deref() == Some("face_parts");
    let is_non_face = matches!(task.as_deref(), Some("person" | "subject" | "sky"));

    if (was_face_parsing || is_face_parts || face_index.is_some())
        && let Some(classes) = ai.get_mut("classes")
    {
        rewrite_classes_v1(classes);
    }
    if !ai.contains_key("capability") {
        ai.insert("capability".to_owned(), Value::from("full"));
    }

    if let Some(idx_val) = face_index {
        if is_non_face {
            return Err(err(
                1,
                format!("{path}/ai/face_index"),
                "face_index is not allowed for non-face AI task",
            ));
        }
        let k = idx_val.as_u64().ok_or_else(|| {
            err(
                1,
                format!("{path}/ai/face_index"),
                "expected non-negative integer",
            )
        })?;
        owner_obj.insert("face_ref".to_owned(), legacy_face_ref(k));
    } else if is_face_parts && !owner_obj.contains_key("face_ref") {
        return Err(err(
            1,
            format!("{path}/ai"),
            "face_parts mask missing face_index",
        ));
    }
    Ok(())
}

fn migrate_snapshots_v1(snapshots: Option<&mut Value>) -> Result<(), MigrateError> {
    let Some(val) = snapshots else {
        return Ok(());
    };
    if val.is_null() {
        return Ok(());
    }
    let arr = val
        .as_array_mut()
        .ok_or_else(|| err(1, "/snapshots", "expected array"))?;
    for (i, snap) in arr.iter_mut().enumerate() {
        let snap_obj = snap
            .as_object_mut()
            .ok_or_else(|| err(1, format!("/snapshots/{i}"), "expected object"))?;
        let Some(state) = snap_obj.get_mut("state") else {
            continue;
        };
        if state.is_null() {
            continue;
        }
        let state_obj = state
            .as_object_mut()
            .ok_or_else(|| err(1, format!("/snapshots/{i}/state"), "expected object"))?;
        if let Some(masks) = state_obj.get_mut("masks") {
            migrate_owner_array_v1(masks, &format!("/snapshots/{i}/state/masks"))?;
        }
        if let Some(retouch) = state_obj.get_mut("retouch") {
            migrate_retouch_v1(retouch, &format!("/snapshots/{i}/state/retouch"))?;
        }
    }
    Ok(())
}

fn migrate_retouch_v2(val: &mut Value, path: &str) -> Result<(), MigrateError> {
    if val.is_null() {
        return Ok(());
    }
    let obj = val
        .as_object_mut()
        .ok_or_else(|| err(2, path, "expected object"))?;
    if let Some(layers) = obj.get_mut("layers") {
        migrate_retouch_layers_v2(layers, &format!("{path}/layers"))?;
    }
    Ok(())
}

fn migrate_retouch_layers_v2(val: &mut Value, path: &str) -> Result<(), MigrateError> {
    if val.is_null() {
        return Ok(());
    }
    let arr = val
        .as_array_mut()
        .ok_or_else(|| err(2, path, "expected array"))?;
    for (i, layer) in arr.iter_mut().enumerate() {
        let layer_obj = layer
            .as_object_mut()
            .ok_or_else(|| err(2, format!("{path}/{i}"), "expected object"))?;
        round_retouch_layer_obj(layer_obj);
    }
    Ok(())
}

fn round_retouch_layer_obj(layer_obj: &mut Map<String, Value>) {
    if let Some(opacity) = layer_obj.get_mut("opacity") {
        round_retouch_float(opacity, 0.0);
    }
    if let Some(Value::Object(params)) = layer_obj.get_mut("params") {
        round_retouch_params_obj(params);
    }
}

fn round_retouch_params_obj(params: &mut Map<String, Value>) {
    for (k, v) in params.iter_mut() {
        if !RETOUCH_FLOAT_EXEMPT.contains(&k.as_str()) {
            round_retouch_float(v, -100.0);
        }
    }
}

/// Converts a JSON floating-point retouch value to an integer in `min..=100`
/// (`min` = -100 for params, since R04/R05 sliders are signed; 0 for opacity).
///
/// Legacy v1/v2 normalized floats with magnitude in `(0.0, 1.0]` are scaled by 100
/// (matching `v1/full.literaw.json` `0.45`/`0.65` → `v3/full.literaw.json` `45`/`65`
/// and SPEC-R01 plan §5). Existing JSON integers are left untouched.
#[allow(clippy::cast_possible_truncation)]
fn round_retouch_float(v: &mut Value, min: f64) {
    let Value::Number(n) = v else { return };
    if !n.is_f64() {
        return;
    }
    let Some(f) = n.as_f64() else { return };
    let scaled = if f.abs() <= 1.0 { f * 100.0 } else { f };
    *v = Value::from(scaled.round().clamp(min, 100.0) as i64);
}

fn migrate_snapshots_v2(snapshots: Option<&mut Value>) -> Result<(), MigrateError> {
    let Some(val) = snapshots else {
        return Ok(());
    };
    if val.is_null() {
        return Ok(());
    }
    let arr = val
        .as_array_mut()
        .ok_or_else(|| err(2, "/snapshots", "expected array"))?;
    for (i, snap) in arr.iter_mut().enumerate() {
        let snap_obj = snap
            .as_object_mut()
            .ok_or_else(|| err(2, format!("/snapshots/{i}"), "expected object"))?;
        let Some(state) = snap_obj.get_mut("state") else {
            continue;
        };
        if state.is_null() {
            continue;
        }
        let state_obj = state
            .as_object_mut()
            .ok_or_else(|| err(2, format!("/snapshots/{i}/state"), "expected object"))?;
        if let Some(retouch) = state_obj.get_mut("retouch") {
            migrate_retouch_v2(retouch, &format!("/snapshots/{i}/state/retouch"))?;
        }
    }
    Ok(())
}

/// Migrates `history.entries[*].patch`. Never fails the whole document (`migrations.md` §2):
/// corrupt `history` is removed with `warn`; untransformable entries are dropped with `warn`
/// and `head` is adjusted accordingly.
fn migrate_history(
    root: &mut Map<String, Value>,
    from: u32,
    migrate_op: fn(&mut Value) -> Result<(), &'static str>,
) {
    let Some(history_val) = root.get_mut("history") else {
        return;
    };
    if history_val.is_null() {
        return;
    }
    let Some(history) = history_val.as_object_mut() else {
        tracing::warn!(
            from,
            path = "/history",
            "dropping non-object history during migration"
        );
        root.remove("history");
        return;
    };
    let Some(entries_val) = history.get_mut("entries") else {
        return;
    };
    if entries_val.is_null() {
        return;
    }
    let Some(entries) = entries_val.as_array_mut() else {
        tracing::warn!(
            from,
            path = "/history/entries",
            "dropping history with non-array entries during migration"
        );
        root.remove("history");
        return;
    };

    let old_entries = std::mem::take(entries);
    let old_head = history
        .get("head")
        .and_then(Value::as_u64)
        .and_then(|h| usize::try_from(h).ok())
        .unwrap_or(0);
    let mut new_head = old_head;
    let mut kept = Vec::with_capacity(old_entries.len());

    for (idx, mut entry) in old_entries.into_iter().enumerate() {
        if let Err(reason) = migrate_history_entry(&mut entry, migrate_op) {
            tracing::warn!(
                from,
                entry_index = idx,
                reason,
                "dropping history entry during migration"
            );
            if idx < old_head {
                new_head = new_head.saturating_sub(1);
            }
        } else {
            kept.push(entry);
        }
    }

    let kept_len = kept.len();
    history.insert("entries".to_owned(), Value::Array(kept));
    if history.contains_key("head") {
        history.insert("head".to_owned(), Value::from(new_head.min(kept_len)));
    }
}

fn migrate_history_entry(
    entry: &mut Value,
    migrate_op: fn(&mut Value) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let entry_obj = entry.as_object_mut().ok_or("entry must be an object")?;
    let patch = entry_obj
        .get_mut("patch")
        .and_then(Value::as_array_mut)
        .ok_or("entry missing patch array")?;
    for op in patch {
        migrate_op(op)?;
    }
    Ok(())
}

fn for_value_and_old(
    op_obj: &mut Map<String, Value>,
    mut f: impl FnMut(&mut Value) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if let Some(v) = op_obj.get_mut("value") {
        f(v)?;
    }
    if let Some(o) = op_obj.get_mut("old") {
        f(o)?;
    }
    Ok(())
}

fn path_segments(path: &str) -> Vec<&str> {
    path.strip_prefix('/')
        .map_or_else(Vec::new, |s| s.split('/').collect())
}

fn is_owner_path(segs: &[&str]) -> bool {
    matches!(segs, ["masks", _] | ["retouch", "layers", _])
}

fn is_ai_object_path(segs: &[&str]) -> bool {
    matches!(segs, ["masks", _, "ai"] | ["retouch", "layers", _, "ai"])
}

fn migrate_patch_op_v1(op: &mut Value) -> Result<(), &'static str> {
    let op_obj = op.as_object_mut().ok_or("patch op must be an object")?;
    let path = op_obj
        .get("path")
        .and_then(Value::as_str)
        .ok_or("patch op missing string path")?
        .to_owned();
    if path != "/masks"
        && !path.starts_with("/masks/")
        && path != "/retouch"
        && !path.starts_with("/retouch/")
    {
        return Ok(());
    }

    if let Some(owner_path) = path.strip_suffix("/ai/face_index") {
        for_value_and_old(op_obj, |v| {
            *v = value_to_legacy_face_ref(v)?;
            Ok(())
        })?;
        op_obj.insert(
            "path".to_owned(),
            Value::from(format!("{owner_path}/face_ref")),
        );
        return Ok(());
    }
    if path.ends_with("/face_index") {
        return Err("unexpected face_index patch path");
    }
    if path.ends_with("/ai/task") {
        return for_value_and_old(op_obj, |v| {
            if v.as_str() == Some("face_parsing") {
                *v = Value::from("face_parts");
            }
            Ok(())
        });
    }
    if path.ends_with("/ai/classes") {
        return for_value_and_old(op_obj, |v| {
            rewrite_classes_v1(v);
            Ok(())
        });
    }
    if path.contains("/ai/classes/") {
        return for_value_and_old(op_obj, |v| {
            if v.as_str() == Some("skin") {
                *v = Value::from("face_skin");
            }
            Ok(())
        });
    }

    let segs = path_segments(&path);
    if is_ai_object_path(&segs) {
        return for_value_and_old(op_obj, |v| {
            let Some(ai) = v.as_object_mut() else {
                return Ok(());
            };
            if ai.contains_key("face_index") {
                return Err("cannot split face_index from /ai patch op");
            }
            if ai.get("task").and_then(Value::as_str) == Some("face_parsing") {
                ai.insert("task".to_owned(), Value::from("face_parts"));
            }
            if let Some(classes) = ai.get_mut("classes") {
                rewrite_classes_v1(classes);
            }
            if !ai.contains_key("capability") {
                ai.insert("capability".to_owned(), Value::from("full"));
            }
            Ok(())
        });
    }
    if is_owner_path(&segs) {
        return for_value_and_old(op_obj, |v| {
            if v.is_object() {
                migrate_ai_owner_v1(v, &path).map_err(|_| "invalid ai owner in patch op")?;
            }
            Ok(())
        });
    }
    match path.as_str() {
        "/masks" => for_value_and_old(op_obj, |v| {
            migrate_owner_array_v1(v, "/masks").map_err(|_| "invalid masks in patch op")
        }),
        "/retouch" => for_value_and_old(op_obj, |v| {
            migrate_retouch_v1(v, "/retouch").map_err(|_| "invalid retouch in patch op")
        }),
        "/retouch/layers" => for_value_and_old(op_obj, |v| {
            migrate_owner_array_v1(v, "/retouch/layers")
                .map_err(|_| "invalid retouch.layers in patch op")
        }),
        _ => Ok(()),
    }
}

fn migrate_patch_op_v2(op: &mut Value) -> Result<(), &'static str> {
    let op_obj = op.as_object_mut().ok_or("patch op must be an object")?;
    let path = op_obj
        .get("path")
        .and_then(Value::as_str)
        .ok_or("patch op missing string path")?
        .to_owned();
    if path != "/retouch" && !path.starts_with("/retouch/") {
        return Ok(());
    }

    let segs = path_segments(&path);
    match segs.as_slice() {
        ["retouch"] => for_value_and_old(op_obj, |v| {
            migrate_retouch_v2(v, "/retouch").map_err(|_| "invalid retouch in patch op")
        }),
        ["retouch", "layers"] => for_value_and_old(op_obj, |v| {
            migrate_retouch_layers_v2(v, "/retouch/layers")
                .map_err(|_| "invalid retouch.layers in patch op")
        }),
        ["retouch", "layers", _] => for_value_and_old(op_obj, |v| {
            if let Some(obj) = v.as_object_mut() {
                round_retouch_layer_obj(obj);
            }
            Ok(())
        }),
        ["retouch", "layers", _, "opacity"] => for_value_and_old(op_obj, |v| {
            round_retouch_float(v, 0.0);
            Ok(())
        }),
        ["retouch", "layers", _, "params"] => for_value_and_old(op_obj, |v| {
            if let Some(obj) = v.as_object_mut() {
                round_retouch_params_obj(obj);
            }
            Ok(())
        }),
        ["retouch", "layers", _, "params", field] => {
            if RETOUCH_FLOAT_EXEMPT.contains(field) {
                Ok(())
            } else {
                for_value_and_old(op_obj, |v| {
                    round_retouch_float(v, -100.0);
                    Ok(())
                })
            }
        }
        _ => Ok(()),
    }
}
