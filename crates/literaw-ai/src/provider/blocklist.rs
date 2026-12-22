//! GPU/driver combinations the signed lock excludes (`cdn-layout.md` §6).

use super::AdapterInfo;
use crate::runtime::{BlockedPrecision, BlocklistRule, LockEntry, Precision};

pub(super) fn blocks(
    rules: &[BlocklistRule],
    adapter: &AdapterInfo,
    entry: &LockEntry,
    precision: Precision,
) -> bool {
    rules.iter().any(|rule| {
        hex(&rule.vendor_id) == Some(adapter.vendor_id)
            && (rule.device_ids.is_empty()
                || rule
                    .device_ids
                    .iter()
                    .any(|id| hex(id) == Some(adapter.device_id)))
            && (rule.precision != Some(BlockedPrecision::Fp16) || precision == Precision::Fp16)
            && (rule.models.is_empty()
                || rule
                    .models
                    .iter()
                    .any(|m| *m == entry.id || *m == super::model_key(entry)))
            && !outside_range(rule, &adapter.driver_version)
    })
}

fn hex(id: &str) -> Option<u32> {
    u32::from_str_radix(id.strip_prefix("0x")?, 16).ok()
}

/// Both ends are inclusive. A version that does not parse is never outside, so it stays blocked.
fn outside_range(rule: &BlocklistRule, driver: &str) -> bool {
    let version = |s: &str| -> Option<Vec<u32>> { s.split('.').map(|n| n.parse().ok()).collect() };
    let Some(driver) = version(driver) else {
        return false;
    };
    let end = |bound: &Option<String>| bound.as_deref().and_then(version);
    end(&rule.driver_min).is_some_and(|min| driver < min)
        || end(&rule.driver_max).is_some_and(|max| driver > max)
}
