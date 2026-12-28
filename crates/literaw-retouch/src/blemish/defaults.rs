//! Automatic selection per retouch level and context profile (spec §6.1).

use super::BlemishKind;

/// What `ret_apply_auto` enables for one face.
#[derive(Debug, Clone, PartialEq)]
pub struct R02Defaults {
    /// Kinds selected automatically.
    pub kinds: Vec<BlemishKind>,
    /// `dark_circle` amount; `None` = no layer.
    pub dark_circle: Option<u8>,
}

/// `None` creates no R02 layer: level 0, unknown level or `newborn`. An unknown
/// `context_id` uses the level defaults; `male` is the legacy alias of `mens`.
#[must_use]
pub fn level_defaults(level: u8, context_id: Option<&str>) -> Option<R02Defaults> {
    use BlemishKind::{Acne, DarkSpot};
    let (mut kinds, mut dark_circle) = match level {
        1 => (vec![Acne], None),
        2 => (vec![Acne, DarkSpot], Some(30)),
        3 => (vec![Acne, DarkSpot], Some(50)),
        _ => return None,
    };
    match context_id {
        Some("newborn") => return None,
        Some("elderly") => dark_circle = dark_circle.map(|amount: u8| amount.min(20)),
        Some("mens" | "male" | "corporate") => kinds.truncate(1),
        _ => {}
    }
    Some(R02Defaults { kinds, dark_circle })
}
