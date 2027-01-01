//! Aesthetic guardrails and Context Profile resolution (SPEC-R06).

mod context;
mod rules_face;
mod rules_image;
mod types;
mod vectorscope;

pub use context::*;
pub use rules_face::face_rules;
pub use rules_image::{feature_identity_rules, image_rules};
pub use types::*;
pub use vectorscope::skin_line_dev_deg;
