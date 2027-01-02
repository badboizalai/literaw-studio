//! Aesthetic guardrails and Context Profile resolution (SPEC-R06).

mod actions;
mod context;
mod engine;
mod hysteresis;
mod limit;
mod meter;
mod rules_face;
mod rules_image;
mod types;
mod vectorscope;

pub use actions::{ActionDiff, ActionMeasurements, ActionPlan, FaceMeasure, plan_action};
pub use context::*;
pub use engine::{DefaultGuardrailEngine, dismiss_active, record_dismiss};
pub use limit::{LimitError, LimitParams, LiquifyMeasure, ProposedLayer, limit};
pub use meter::{MeterZone, effective_level, meter_for_face, plastic_score};
pub use rules_face::face_rules;
pub use rules_image::{feature_identity_rules, image_rules};
pub use types::*;
pub use vectorscope::skin_line_dev_deg;
