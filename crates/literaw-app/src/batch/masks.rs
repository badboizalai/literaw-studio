//! Keep the original JSON envelopes so unknown mask fields survive a paste.

use literaw_core::params::mask::MAX_MASKS;
use serde_json::Value;

use super::SkipReason;

fn portable_shape(shape: &Value) -> bool {
    shape["face_ref"].is_null()
        && match shape["type"].as_str() {
            Some("linear" | "radial" | "luminance" | "color") => true,
            Some("ai") => matches!(
                shape["ai"]["task"].as_str(),
                Some("subject" | "sky" | "person" | "person_seg")
            ),
            _ => false,
        }
}

fn portable(mask: &Value) -> bool {
    portable_shape(mask)
        && mask["components"]
            .as_array()
            .is_none_or(|parts| parts.iter().all(portable_shape))
}

fn clear_cache(shape: &mut Value) {
    if let Some(ai) = shape.get_mut("ai").and_then(Value::as_object_mut) {
        ai.remove("maskset_hash");
    }
}

pub(super) fn copy(masks: &[Value]) -> Vec<Value> {
    masks
        .iter()
        .filter(|m| portable(m))
        .cloned()
        .map(|mut mask| {
            clear_cache(&mut mask);
            if let Some(parts) = mask.get_mut("components").and_then(Value::as_array_mut) {
                parts.iter_mut().for_each(clear_cache);
            }
            mask
        })
        .collect()
}

pub(super) fn merge(target: &[Value], copied: &[Value]) -> Result<Vec<Value>, SkipReason> {
    let kept = target.iter().filter(|m| !portable(m));
    if kept.clone().count() + copied.len() > MAX_MASKS {
        return Err(SkipReason::TooManyMasks);
    }
    // An identical selection should not invalidate the target's cache or reorder its masks.
    if copy(target) == copied {
        return Ok(target.to_vec());
    }
    let mut result: Vec<_> = kept.cloned().collect();
    let mut next = 0;
    for mut mask in copied.iter().cloned() {
        if result.iter().any(|m| m["id"] == mask["id"]) {
            loop {
                let id = format!("m{next}");
                next += 1;
                if !result.iter().chain(copied).any(|m| m["id"] == id) {
                    mask["id"] = Value::String(id);
                    break;
                }
            }
        }
        result.push(mask);
    }
    Ok(result)
}
