//! [`ParamStore`]: the params of one session and their revision (REQ-P02-06, -07, -08).

use std::collections::BTreeSet;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::merge_patch::merge_patch;
use super::{DevelopParams, ParamError, SourceKind};

/// Origin of a develop parameter mutation (`dev://params-changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChangeSource {
    Ui,
    Undo,
    Redo,
    Preset,
    Auto,
    Snapshot,
    Reset,
}

/// One accepted change, for History (SPEC-P13) and the scheduler.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamChange {
    /// `paramsVersion` after the change.
    pub rev: u32,
    /// JSON Pointers of the leaves that changed.
    pub changed_paths: Vec<String>,
    /// Sparse params holding only the changed paths; an absent path means "default".
    pub before: Value,
    pub after: Value,
    pub label: Option<String>,
    pub label_params: Option<Map<String, Value>>,
    pub coalesce_key: Option<String>,
    pub source: ChangeSource,
    pub at: SystemTime,
}

impl ParamChange {
    /// Canonical preset identity used by History label parameters and the coalescing key.
    #[must_use]
    pub fn preset_hash(preset: &Value) -> blake3::Hash {
        blake3::hash(&super::canonical_bytes(preset, super::StepTable::builtin()))
    }
}

/// What [`ParamStore::reset`] puts back to default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResetScope {
    All,
    /// JSON Pointer of a section (`/tone`) or a leaf (`/tone/shadows`).
    Path(String),
}

#[derive(Debug, Clone)]
pub struct ParamStore {
    params: DevelopParams,
    kind: SourceKind,
    rev: u32,
}

impl ParamStore {
    #[must_use]
    pub fn new(initial: DevelopParams, kind: SourceKind) -> Self {
        Self {
            params: initial,
            kind,
            rev: 0,
        }
    }

    #[must_use]
    pub fn get(&self) -> &DevelopParams {
        &self.params
    }

    #[must_use]
    pub fn kind(&self) -> SourceKind {
        self.kind
    }

    /// `paramsVersion`: goes up by exactly 1 per accepted change.
    #[must_use]
    pub fn rev(&self) -> u32 {
        self.rev
    }

    /// Applies an RFC 7396 patch; `null` puts a path back to default. `Ok(None)` if no value
    /// changed (`rev` stays).
    ///
    /// # Errors
    /// [`ParamError`] for an unknown path, wrong type or invalid value; nothing is applied then.
    pub fn apply_merge_patch(
        &mut self,
        patch: &Value,
        label: Option<String>,
        coalesce_key: Option<String>,
        source: ChangeSource,
    ) -> Result<Option<ParamChange>, ParamError> {
        // The merge drops `null` keys, so unknown ones must be caught here.
        let defaults =
            serde_json::to_value(DevelopParams::defaults_for(self.kind)).unwrap_or_default();
        check_known(patch, &defaults, "")?;
        let mut doc = self.params.to_sparse_json(self.kind);
        merge_patch(&mut doc, patch);
        if self.kind == SourceKind::Rgb {
            drop_raw_only(&mut doc);
        }
        let next = DevelopParams::from_sparse_json(&doc, self.kind)?;
        Ok(self.commit(next, label, coalesce_key, source))
    }

    /// Replaces all params (undo, redo, snapshot).
    ///
    /// # Errors
    /// [`ParamError`] if `next` is invalid; nothing is applied then.
    pub fn replace_all(
        &mut self,
        next: DevelopParams,
        source: ChangeSource,
    ) -> Result<Option<ParamChange>, ParamError> {
        next.validate()?;
        Ok(self.commit(next, None, None, source))
    }

    /// Puts `scope` back to the defaults of the source kind, as a normal change.
    ///
    /// # Errors
    /// [`ParamError::UnknownPath`] if the path does not exist; other [`ParamError`]s if the
    /// default breaks a constraint with the values that stay.
    pub fn reset(&mut self, scope: &ResetScope) -> Result<Option<ParamChange>, ParamError> {
        let next = match scope {
            ResetScope::All => DevelopParams::defaults_for(self.kind),
            ResetScope::Path(path) => {
                let unknown = || ParamError::UnknownPath { path: path.clone() };
                let defaults = serde_json::to_value(DevelopParams::defaults_for(self.kind))
                    .unwrap_or_default();
                let mut doc = serde_json::to_value(&self.params).unwrap_or_default();
                let default = defaults.pointer(path).ok_or_else(unknown)?;
                doc.pointer_mut(path)
                    .ok_or_else(unknown)?
                    .clone_from(default);
                DevelopParams::from_sparse_json(&doc, self.kind)?
            }
        };
        self.replace_all(next, ChangeSource::Reset)
    }

    fn commit(
        &mut self,
        next: DevelopParams,
        label: Option<String>,
        coalesce_key: Option<String>,
        source: ChangeSource,
    ) -> Option<ParamChange> {
        let mut changed_paths = Vec::new();
        let (before, after) = diff(
            Some(&self.params.to_sparse_json(self.kind)),
            Some(&next.to_sparse_json(self.kind)),
            "",
            &mut changed_paths,
        );
        if changed_paths.is_empty() {
            return None;
        }
        self.params = next;
        self.rev += 1;
        let empty = || Value::Object(Map::new());
        Some(ParamChange {
            rev: self.rev,
            changed_paths,
            before: before.unwrap_or_else(empty),
            after: after.unwrap_or_else(empty),
            label,
            label_params: None,
            coalesce_key,
            source,
            at: SystemTime::now(),
        })
    }
}

/// Fails on the first key of `patch` that the params do not have.
fn check_known(patch: &Value, defaults: &Value, at: &str) -> Result<(), ParamError> {
    if let (Some(patch), Some(defaults)) = (patch.as_object(), defaults.as_object()) {
        for (key, value) in patch {
            let at = format!("{at}/{key}");
            let Some(default) = defaults.get(key) else {
                return Err(ParamError::UnknownPath { path: at });
            };
            check_known(value, default, &at)?;
        }
    }
    Ok(())
}

/// RGB sources ignore the RAW-only params, which stay at their RGB default (REQ-P02-22).
fn drop_raw_only(doc: &mut Value) {
    if let Some(doc) = doc.as_object_mut() {
        doc.remove("demosaic");
        if let Some(exposure) = doc.get_mut("exposure").and_then(Value::as_object_mut) {
            exposure.remove("hl_reconstruct");
        }
    }
}

/// Appends the leaves where two sparse documents differ to `paths` and returns both sides cut
/// down to those leaves.
fn diff(
    a: Option<&Value>,
    b: Option<&Value>,
    path: &str,
    paths: &mut Vec<String>,
) -> (Option<Value>, Option<Value>) {
    if a == b {
        return (None, None);
    }
    let (map_a, map_b) = (a.and_then(Value::as_object), b.and_then(Value::as_object));
    if map_a.is_none() && map_b.is_none() {
        paths.push(path.to_owned());
        return (a.cloned(), b.cloned());
    }
    let keys: BTreeSet<&String> = [map_a, map_b]
        .into_iter()
        .flatten()
        .flat_map(Map::keys)
        .collect();
    let (mut out_a, mut out_b) = (Map::new(), Map::new());
    for key in keys {
        let (x, y) = diff(
            map_a.and_then(|m| m.get(key)),
            map_b.and_then(|m| m.get(key)),
            &format!("{path}/{key}"),
            paths,
        );
        out_a.extend(x.map(|v| (key.clone(), v)));
        out_b.extend(y.map(|v| (key.clone(), v)));
    }
    let non_empty = |m: Map<String, Value>| (!m.is_empty()).then_some(Value::Object(m));
    (non_empty(out_a), non_empty(out_b))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use super::{ChangeSource, ParamChange, ParamStore, ResetScope};
    use crate::params::{DevelopParams, ParamError, SourceKind};

    fn store(kind: SourceKind) -> ParamStore {
        ParamStore::new(DevelopParams::defaults_for(kind), kind)
    }

    fn ui(s: &mut ParamStore, patch: &Value) -> Result<Option<ParamChange>, ParamError> {
        s.apply_merge_patch(patch, None, None, ChangeSource::Ui)
    }

    /// The merge patch that sets `paths` to their value in `side` (absent = default = `null`).
    fn patch_to(paths: &[String], side: &Value) -> Value {
        let mut patch = json!({});
        for path in paths {
            let mut slot = &mut patch;
            for key in path.split('/').skip(1) {
                slot = &mut slot[key];
            }
            *slot = side.pointer(path).cloned().unwrap_or(Value::Null);
        }
        patch
    }

    // TC-UNIT-PARAM-004 (AC-P02-05)
    #[test]
    fn valid_patch_bumps_rev_once_and_bad_patch_changes_nothing() {
        let mut s = store(SourceKind::Raw);
        for v in 1..=7 {
            ui(&mut s, &json!({"vibrance": v})).unwrap();
        }
        assert_eq!(s.rev(), 7);

        let change = s
            .apply_merge_patch(
                &json!({"tone": {"shadows": 25}}),
                Some("common.history.tone.shadows".into()),
                Some("shadows#1".into()),
                ChangeSource::Ui,
            )
            .unwrap()
            .unwrap();
        assert_eq!((s.rev(), change.rev), (8, 8));
        assert_eq!(change.changed_paths, ["/tone/shadows"]);
        assert_eq!(change.before, json!({}));
        assert_eq!(change.after, json!({"tone": {"shadows": 25}}));
        assert_eq!(change.label.as_deref(), Some("common.history.tone.shadows"));
        assert_eq!(change.coalesce_key.as_deref(), Some("shadows#1"));

        let err = ui(&mut s, &json!({"tone": {"shadows": 250, "highlights": 10}})).unwrap_err();
        assert_eq!(
            err,
            ParamError::Range {
                path: "/tone/shadows".into(),
                min: -100.0,
                max: 100.0
            }
        );
        assert_eq!((s.rev(), s.get().tone.highlights), (8, 0));
        assert_eq!(s.get().tone.shadows, 25);
    }

    // TC-UNIT-PARAM-004 (REQ-P02-07: unknown path, wrong type, structure limits)
    #[test]
    fn rejects_unknown_paths_wrong_types_and_oversized_arrays() {
        let points: Vec<[f32; 2]> = (0..17u8).map(|i| [f32::from(i) / 16.0, 0.5]).collect();
        let mut s = store(SourceKind::Raw);
        for (patch, want) in [
            (json!({"nope": 1}), "/nope"),
            (json!({"nope": null}), "/nope"),
            (json!({"tone": {"nope": null}}), "/tone/nope"),
            (json!({"tone": {"shadows": "25"}}), "/tone/shadows"),
            (json!({"tone": {"shadows": 1.5}}), "/tone/shadows"),
            (json!({"tone": {"shadows": {"x": 1}}}), "/tone/shadows"),
            (json!({"tone": 5}), "/tone"),
            (json!({"exposure": {"ev": 1e300}}), "/exposure/ev"),
            (json!({"curve": {"rgb": points}}), "/curve/rgb"),
            (json!({"masks": vec![json!({}); 33]}), "/masks"),
            (json!([]), ""),
            (json!(null), ""),
        ] {
            let got = match ui(&mut s, &patch).unwrap_err() {
                ParamError::UnknownPath { path }
                | ParamError::Type { path, .. }
                | ParamError::Range { path, .. }
                | ParamError::NonFinite { path }
                | ParamError::Constraint { path, .. } => path,
            };
            assert_eq!(got, want, "{patch}");
        }
        assert_eq!(s.rev(), 0);
        assert_eq!(s.get(), &DevelopParams::default());
    }

    #[test]
    fn patch_without_effect_is_not_a_change() {
        let mut s = store(SourceKind::Raw);
        for patch in [
            json!({}),
            json!({"tone": {}}),
            json!({"tone": null, "sharpen": {"amount": 40}, "exposure": {"ev": -0.0}}),
        ] {
            assert_eq!(ui(&mut s, &patch), Ok(None), "{patch}");
        }
        assert_eq!(s.rev(), 0);
    }

    // REQ-P02-06: `null` = default of the source kind, not zero.
    #[test]
    fn null_restores_the_default() {
        let mut s = store(SourceKind::Raw);
        ui(
            &mut s,
            &json!({"sharpen": {"amount": 90}, "tone": {"blacks": -5, "whites": 5}}),
        )
        .unwrap();
        let change = ui(&mut s, &json!({"sharpen": {"amount": null}, "tone": null}))
            .unwrap()
            .unwrap();
        assert_eq!(s.get().sharpen.amount, 40);
        assert_eq!(
            change.changed_paths,
            ["/sharpen/amount", "/tone/blacks", "/tone/whites"]
        );
        assert_eq!(change.after, json!({}));
    }

    // REQ-P02-22: RAW-only params in a patch for an RGB source are ignored, even invalid ones.
    #[test]
    fn rgb_source_ignores_raw_only_params() {
        let mut s = store(SourceKind::Rgb);
        let patch = json!({
            "demosaic": {"method": "bogus"},
            "exposure": {"hl_reconstruct": "clip", "ev": 1.0},
        });
        let change = ui(&mut s, &patch).unwrap().unwrap();
        assert_eq!(change.changed_paths, ["/exposure/ev"]);
        assert_eq!(ui(&mut s, &json!({"demosaic": {"method": "hq"}})), Ok(None));
    }

    // TC-UNIT-PARAM-005 (AC-P02-06)
    #[test]
    fn reset_by_section_path_and_all() {
        for kind in [SourceKind::Raw, SourceKind::Rgb] {
            let mut s = store(kind);
            let edit = json!({
                "tone": {"shadows": 25, "contrast": -10},
                "exposure": {"ev": 1.5},
                "hsl": {"red": {"h": 5}},
                "sharpen": {"amount": 90},
                "look": {"lut_id": "vn_film_01"},
            });
            ui(&mut s, &edit).unwrap();

            let change = s.reset(&ResetScope::Path("/tone".into())).unwrap().unwrap();
            assert_eq!((change.rev, change.source), (2, ChangeSource::Reset));
            assert_eq!(change.changed_paths, ["/tone/contrast", "/tone/shadows"]);
            let mut rest = edit.clone();
            rest.as_object_mut().unwrap().remove("tone");
            assert_eq!(s.get().to_sparse_json(kind), rest);
            assert_eq!(s.reset(&ResetScope::Path("/tone".into())), Ok(None));

            s.reset(&ResetScope::Path("/exposure/ev".into())).unwrap();
            assert!(s.get().exposure.ev.abs() < f32::EPSILON);

            let change = s.reset(&ResetScope::All).unwrap().unwrap();
            assert_eq!((change.rev, change.source), (4, ChangeSource::Reset));
            assert_eq!(s.get().to_sparse_json(kind), json!({}));

            for bad in ["/nope", "/tone/nope", "tone", "/"] {
                assert_eq!(
                    s.reset(&ResetScope::Path(bad.into())),
                    Err(ParamError::UnknownPath { path: bad.into() })
                );
            }
            assert_eq!(s.rev(), 4);
        }
    }

    #[test]
    fn replace_all_validates_and_reports_the_source() {
        let mut s = store(SourceKind::Raw);
        let mut next = DevelopParams::default();
        next.tone.shadows = 250;
        assert!(s.replace_all(next.clone(), ChangeSource::Undo).is_err());
        assert_eq!(s.rev(), 0);
        next.tone.shadows = 50;
        let change = s.replace_all(next, ChangeSource::Undo).unwrap().unwrap();
        assert_eq!((change.rev, change.source), (1, ChangeSource::Undo));
    }

    /// Valid patches over leaves of every kind: int, float, bool, enum, nullable string, points,
    /// a source-dependent default and an envelope. `None` leaves the path out, `null` resets it.
    fn arb_patch() -> impl Strategy<Value = Value> {
        fn leaf(v: impl Strategy<Value = Value> + 'static) -> BoxedStrategy<Option<Value>> {
            prop_oneof![Just(None), Just(Some(Value::Null)), v.prop_map(Some)].boxed()
        }
        let leaves = vec![
            ("/tone/shadows", leaf((-100i16..=100).prop_map(Value::from))),
            (
                "/tone/contrast",
                leaf((-100i16..=100).prop_map(Value::from)),
            ),
            ("/vibrance", leaf((-100i16..=100).prop_map(Value::from))),
            ("/sharpen/amount", leaf((0i16..=150).prop_map(Value::from))),
            ("/exposure/ev", leaf((-5.0f32..=5.0).prop_map(Value::from))),
            (
                "/presence/skin_protect",
                leaf(any::<bool>().prop_map(Value::from)),
            ),
            ("/look/lut_id", leaf("[a-z]{1,8}".prop_map(Value::from))),
            ("/wb/mode", leaf(Just(json!("custom")))),
            ("/hsl/red/h", leaf((-100i16..=100).prop_map(Value::from))),
            (
                "/curve/rgb",
                leaf((0.0f32..=1.0).prop_map(|y| json!([[0.0, 0.0], [1.0, y]]))),
            ),
            (
                "/masks",
                leaf((0usize..4).prop_map(|n| json!(vec![json!({"id": "m1"}); n]))),
            ),
        ];
        let (paths, values): (Vec<_>, Vec<_>) = leaves.into_iter().unzip();
        values.prop_map(move |values| {
            let mut patch = json!({});
            for (path, value) in paths.iter().zip(values) {
                if let Some(value) = value {
                    let mut slot = &mut patch;
                    for key in path.split('/').skip(1) {
                        slot = &mut slot[key];
                    }
                    *slot = value;
                }
            }
            patch
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // TC-UNIT-PARAM-004 (apply(p, diff(p, q)) == q, both ways)
        #[test]
        fn change_replays_forwards_and_backwards(
            first in arb_patch(),
            second in arb_patch(),
            rgb in any::<bool>(),
        ) {
            let mut s = store(if rgb { SourceKind::Rgb } else { SourceKind::Raw });
            ui(&mut s, &first).unwrap();
            let p = s.clone();
            let change = ui(&mut s, &second).unwrap();
            prop_assert_eq!(change.is_some(), p.get() != s.get());
            if let Some(c) = change {
                prop_assert_eq!(c.rev, p.rev() + 1);
                let mut forward = p.clone();
                ui(&mut forward, &patch_to(&c.changed_paths, &c.after)).unwrap();
                prop_assert_eq!(forward.get(), s.get());
                ui(&mut s, &patch_to(&c.changed_paths, &c.before)).unwrap();
                prop_assert_eq!(s.get(), p.get());
            }
        }

        // TC-UNIT-PARAM-004 (atomic: one bad leaf rejects the whole patch)
        #[test]
        fn a_bad_leaf_rejects_the_whole_patch(
            first in arb_patch(),
            mut second in arb_patch(),
            bad in prop::sample::select(vec![
                ("grading", json!({"balance": 101})),
                ("grading", json!({"balance": "x"})),
                ("zzz", json!(null)),
            ]),
        ) {
            let mut s = store(SourceKind::Raw);
            ui(&mut s, &first).unwrap();
            let before = s.clone();
            second[bad.0] = bad.1;
            prop_assert!(ui(&mut s, &second).is_err());
            prop_assert_eq!(s.get(), before.get());
            prop_assert_eq!(s.rev(), before.rev());
        }
    }
}
