//! Runtime license gate (REQ-M02-02, constitution 8.3).

use super::{Date, LockEntry, Verdict};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildProfile {
    Dev,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision {
    Allowed,
    Denied(GateReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateReason {
    MissingLicense,
    Red,
    YellowUnapproved,
    ApprovalExpired,
    DevOnlyInRelease,
    NotShipped,
    Revoked,
}

/// Pure decision whether a session may be created for `entry`.
///
/// `dev_models_feature` is the `dev-models` cargo feature of the caller.
/// An approval is still valid on its `expires` day.
#[must_use]
pub fn license_gate(
    entry: &LockEntry,
    profile: BuildProfile,
    dev_models_feature: bool,
    today: Date,
) -> GateDecision {
    use GateDecision::Denied;

    if entry.dev_only && profile == BuildProfile::Release {
        return Denied(GateReason::DevOnlyInRelease);
    }
    if entry.revoked {
        return Denied(GateReason::Revoked);
    }
    let l = &entry.licenses;
    if ![&l.code, &l.weights, &l.dataset]
        .iter()
        .all(|x| x.as_ref().is_some_and(|x| !x.evidence.is_empty()))
    {
        return Denied(GateReason::MissingLicense);
    }
    match (entry.verdict, &entry.approval) {
        (Verdict::Red, _) => return Denied(GateReason::Red),
        (Verdict::Yellow, None) => return Denied(GateReason::YellowUnapproved),
        (Verdict::Yellow, Some(a)) if a.expires.is_some_and(|e| today > e) => {
            return Denied(GateReason::ApprovalExpired);
        }
        _ => {}
    }
    let shipped = if entry.dev_only {
        dev_models_feature
    } else {
        entry.ship
    };
    if !shipped {
        return Denied(GateReason::NotShipped);
    }
    GateDecision::Allowed
}
