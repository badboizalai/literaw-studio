//! SPEC-R06 T-R06-07: `guard_*` commands and the payloads of `dev://guard-*`
//! (`contracts/ipc-guardrails.md`). Payloads carry aggregate measures only, no boxes or paths.

use std::collections::BTreeMap;
use std::sync::Arc;

use literaw_core::guard::{
    Action, ActionDiff, ActionMeasurements, LimitItem, LimitReport, LimitSource, MeterBars,
    ResolvedContext, Rule, Severity, Warning,
};
use literaw_retouch::guard::MessageParam;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};

use super::error::{ErrorCode, IpcError, ParamValue};
use super::events::{
    DevGuardBatch, DevGuardChanged, DevGuardLimit, DevGuardMeter, MAX_EVENT_PAYLOAD, ParamsVersion,
    emit_checked, serialized_event_size,
};
use super::guard::ipc_guard;
use super::version::SessionRegistry;
use crate::session::commands::ParamsJson;

/// Same names as the enum of SPEC-R06, which has no specta type.
macro_rules! mirror {
    ($(#[$meta:meta])* $name:ident = $core:ident { $($variant:ident),+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
        $(#[$meta])*
        pub enum $name {
            $($variant),+
        }

        impl From<$core> for $name {
            fn from(v: $core) -> Self {
                match v {
                    $($core::$variant => Self::$variant),+
                }
            }
        }

        impl From<$name> for $core {
            fn from(v: $name) -> Self {
                match v {
                    $($name::$variant => Self::$variant),+
                }
            }
        }
    };
}

mirror!(
    GuardRule = Rule {
        G01,
        G02,
        G03,
        G04,
        G05,
        G06,
        G07,
        G08,
        G09,
        G10,
        G11,
        G12,
        G13
    }
);
mirror!(
    #[serde(rename_all = "lowercase")]
    GuardSeverity = Severity { Info, Yellow, Red }
);
mirror!(
    #[serde(rename_all = "snake_case")]
    GuardAction = Action {
        Natural,
        RestoreTexture,
        ReduceToLimit,
        ProtectLines,
        Why,
        Dismiss
    }
);
mirror!(
    #[serde(rename_all = "lowercase")]
    GuardLimitSource = LimitSource {
        Auto,
        Preset,
        Sync,
        Natural,
        Manual
    }
);

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardWarning {
    pub rule: GuardRule,
    pub severity: GuardSeverity,
    pub face_id: Option<String>,
    pub metric: String,
    pub value: f32,
    pub threshold: f32,
    pub message_key: String,
    pub params: BTreeMap<String, ParamValue>,
    pub actions: Vec<GuardAction>,
}

impl From<&Warning> for GuardWarning {
    fn from(w: &Warning) -> Self {
        Self {
            rule: w.rule.into(),
            severity: w.severity.into(),
            face_id: w.face_id.clone(),
            metric: w.metric.clone(),
            value: w.value,
            threshold: w.threshold,
            message_key: w.message_key.clone(),
            params: w
                .params
                .iter()
                .map(|(key, value)| {
                    let value = match value {
                        MessageParam::Text(s) => ParamValue::Str(s.clone()),
                        MessageParam::Number(n) => ParamValue::Num(f64::from(*n)),
                    };
                    (key.clone(), value)
                })
                .collect(),
            actions: w.actions.iter().map(|&a| a.into()).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardMeterBars {
    pub skin: Option<f32>,
    pub shape: Option<f32>,
    pub color: Option<f32>,
    pub features: Option<f32>,
}

impl From<MeterBars> for GuardMeterBars {
    fn from(b: MeterBars) -> Self {
        Self {
            skin: b.skin,
            shape: b.shape,
            color: b.color,
            features: b.features,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardMeter {
    pub face_id: String,
    pub bars: GuardMeterBars,
    pub plastic: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardLiquifyCaps {
    pub face: f32,
    pub eye: f32,
    pub body: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardContext {
    pub id: String,
    pub retouch_level: u8,
    pub smoothing_pct: f32,
    pub liquify_max_pct: GuardLiquifyCaps,
    pub max_delta_l: f32,
    pub grain_level: u8,
    pub rules_enabled: BTreeMap<String, bool>,
    pub overrides: BTreeMap<String, f32>,
}

impl From<ResolvedContext> for GuardContext {
    fn from(c: ResolvedContext) -> Self {
        Self {
            id: c.id,
            retouch_level: c.retouch_level,
            smoothing_pct: c.smoothing_pct,
            liquify_max_pct: GuardLiquifyCaps {
                face: c.liquify_max_pct.face,
                eye: c.liquify_max_pct.eye,
                body: c.liquify_max_pct.body,
            },
            max_delta_l: c.max_delta_l,
            grain_level: c.grain_level,
            rules_enabled: c
                .rules_enabled
                .into_iter()
                .map(|(rule, on)| (format!("{rule:?}"), on))
                .collect(),
            overrides: c.overrides,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardListResp {
    pub warnings: Vec<GuardWarning>,
    pub meter: Vec<GuardMeter>,
    pub context: GuardContext,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardDiff {
    pub path: String,
    pub from: ParamsJson,
    pub to: ParamsJson,
}

impl From<ActionDiff> for GuardDiff {
    fn from(d: ActionDiff) -> Self {
        Self {
            path: d.path,
            from: ParamsJson(d.from),
            to: ParamsJson(d.to),
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardActionResp {
    pub diff: Vec<GuardDiff>,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardLimitItem {
    pub face_id: Option<String>,
    pub path: String,
    pub requested: i32,
    pub applied: i32,
    pub reason_key: String,
    pub rule: Option<GuardRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GuardLimitReport {
    pub source: GuardLimitSource,
    pub items: Vec<GuardLimitItem>,
}

impl From<&LimitReport> for GuardLimitReport {
    fn from(r: &LimitReport) -> Self {
        let item = |i: &LimitItem| GuardLimitItem {
            face_id: i.face_id.clone(),
            path: i.path.clone(),
            requested: i.requested,
            applied: i.applied,
            reason_key: i.reason_key.clone(),
            rule: i.rule.map(Into::into),
        };
        Self {
            source: r.source.into(),
            items: r.items.iter().map(item).collect(),
        }
    }
}

/// One `dev://guard-*` event.
#[derive(Debug, Clone)]
pub enum GuardEvent {
    Changed(DevGuardChanged),
    Meter(DevGuardMeter),
    Limit(DevGuardLimit),
    Batch(DevGuardBatch),
}

/// Where the sessions and the batch queue send their guard events.
pub type GuardSink = Arc<dyn Fn(GuardEvent) + Send + Sync>;

/// Drops entries from the end until the event fits the IPC limit (REQ-F04-08). The list command
/// and the report kept by the session stay complete.
pub(crate) fn fit<E: Serialize>(event: &mut E, pop: impl Fn(&mut E)) {
    while serialized_event_size(event).is_ok_and(|n| n > MAX_EVENT_PAYLOAD) {
        pop(event);
    }
}

/// The sink of the real app.
#[must_use]
pub fn emit_sink(app: AppHandle) -> GuardSink {
    Arc::new(move |event| {
        let sent = match &event {
            GuardEvent::Changed(e) => emit_checked(&app, e),
            GuardEvent::Meter(e) => emit_checked(&app, e),
            GuardEvent::Limit(e) => emit_checked(&app, e),
            GuardEvent::Batch(e) => emit_checked(&app, e),
        };
        if sent.is_err() {
            tracing::warn!("guard event not sent");
        }
    })
}

/// # Errors
/// `E_NOT_FOUND` for an unknown session.
#[tauri::command]
pub async fn guard_list(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<GuardListResp, IpcError> {
    ipc_guard("guard_list", || async {
        Ok::<_, IpcError>(sessions.get(&session_id)?.guard_list())
    })
    .await
}

/// With `preview` only the changes and their version come back; a commit must send that version.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown session; `E_INVALID_ARG` for an action that changes nothing or a
/// commit without a version; `E_INVALID_STATE` once the warning or the version is out of date.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // `ipc-guardrails.md` §1
pub async fn guard_action(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    rule: GuardRule,
    face_id: Option<String>,
    action: GuardAction,
    preview: bool,
    expected_params_version: Option<u32>,
) -> Result<GuardActionResp, IpcError> {
    ipc_guard("guard_action", || async {
        let session = sessions.get(&session_id)?;
        let (rule, action, face) = (rule.into(), action.into(), face_id.as_deref());
        let (diff, params_version) = if preview {
            // shortcut: no render measures yet, so reductions that need them are not offered.
            let plan =
                session.preview_guard_action(rule, face, action, &ActionMeasurements::default())?;
            (plan.diff, plan.params_version)
        } else {
            let expected = expected_params_version.ok_or_else(|| {
                IpcError::new(ErrorCode::InvalidArg).with_param("path", "/expectedParamsVersion")
            })?;
            let diff = session.guard_preview_diff();
            let version = session.commit_guard_action(rule, face, action, expected)?;
            (diff, version.params_version)
        };
        Ok::<_, IpcError>(GuardActionResp {
            diff: diff.into_iter().map(Into::into).collect(),
            params_version,
        })
    })
    .await
}

/// # Errors
/// `E_NOT_FOUND` for an unknown session; `E_INVALID_STATE` if the warning is gone.
#[tauri::command]
pub async fn guard_dismiss(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    rule: GuardRule,
    face_id: Option<String>,
) -> Result<(), IpcError> {
    ipc_guard("guard_dismiss", || async {
        sessions
            .get(&session_id)?
            .dismiss_guard(rule.into(), face_id.as_deref())
    })
    .await
}

/// # Errors
/// `E_NOT_FOUND` for an unknown session; `E_INVALID_STATE` for an expired or used report.
#[tauri::command]
pub async fn guard_apply_full(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    report_id: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("guard_apply_full", || async {
        sessions.get(&session_id)?.guard_apply_full(&report_id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-INT-GRD-005
    #[test]
    fn an_oversized_event_loses_its_tail_only() {
        let mut event = vec!["x".repeat(1000); 100];
        fit(&mut event, |e| {
            e.pop();
        });
        assert!((10..100).contains(&event.len()));
        assert!(serialized_event_size(&event).is_ok_and(|n| n <= MAX_EVENT_PAYLOAD));
    }
}
