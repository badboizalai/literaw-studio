//! Manifest validation for SPEC-R02 blemish QA labeling datasets (`T-R02-14`).

pub mod skin_bias;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum total images required across `tune_60` + `holdout_40` (blemish-rules §8, Q3).
pub const MIN_TOTAL_IMAGES: usize = 250;
/// Minimum images required in `holdout_40` (blemish-rules §8).
pub const MIN_HOLDOUT_IMAGES: usize = 100;
/// Minimum valid faces required per Monk group in `holdout_40` (blemish-rules §8, skin-common §7).
pub const MIN_HOLDOUT_FACES_PER_MONK_GROUP: usize = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlemishManifest {
    pub schema_version: u32,
    pub dataset_version: String,
    pub purpose: String,
    pub samples: Vec<SampleEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampleEntry {
    pub sample_id: String,
    pub subject_id: String,
    pub split: Split,
    pub sha256: String,
    pub source_type: SourceType,
    pub release_id: String,
    pub release_scopes: Vec<ReleaseScope>,
    pub release_status: ReleaseStatus,
    pub lighting: Lighting,
    pub annotators: Vec<String>,
    pub had_disagreement: bool,
    pub adjudicator: Option<String>,
    pub faces: Vec<FaceEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Tune60,
    Holdout40,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    VolunteerShoot,
    PartnerPhotographer,
    Synthetic,
    UserPhoto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseScope {
    Testing,
    DocsMarketing,
    PublicDemo,
    Training,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseStatus {
    Active,
    Expired,
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lighting {
    Studio,
    Outdoor,
    WarmIndoor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MonkGroup {
    #[serde(rename = "1-3")]
    M1To3,
    #[serde(rename = "4-5")]
    M4To5,
    #[serde(rename = "6-7")]
    M6To7,
    #[serde(rename = "8-10")]
    M8To10,
}

impl MonkGroup {
    pub const ALL: [Self; 4] = [Self::M1To3, Self::M4To5, Self::M6To7, Self::M8To10];

    #[must_use]
    pub const fn from_score(score: u8) -> Option<Self> {
        match score {
            1..=3 => Some(Self::M1To3),
            4..=5 => Some(Self::M4To5),
            6..=7 => Some(Self::M6To7),
            8..=10 => Some(Self::M8To10),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceEntry {
    pub face_id: u32,
    pub monk_score: u8,
    pub monk_group: MonkGroup,
    pub valid_metrics: bool,
    pub spots: Vec<SpotEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpotEntry {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: SpotKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotKind {
    Acne,
    DarkSpot,
    Mole,
    Scar,
    FreckleField,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoldoutCoverage {
    pub total_images: usize,
    pub holdout_images: usize,
    pub holdout_valid_faces_by_monk: BTreeMap<MonkGroup, usize>,
    pub insufficient_monk_groups: Vec<MonkGroup>,
    pub meets_section8_minimums: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("unsupported schema_version: {0}")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid purpose '{0}': v1 dataset must be qa_eval_only_no_v1_training")]
    InvalidPurpose(String),
    #[error("sample '{sample_id}': duplicate sample_id")]
    DuplicateSampleId { sample_id: String },
    #[error("sample '{sample_id}': user photos are forbidden in QA manifest")]
    UserPhotoForbidden { sample_id: String },
    #[error("sample '{sample_id}': missing release_id")]
    MissingReleaseId { sample_id: String },
    #[error("sample '{sample_id}': release is not active ({status:?})")]
    InactiveRelease {
        sample_id: String,
        status: ReleaseStatus,
    },
    #[error("sample '{sample_id}': release_scopes must include testing")]
    MissingTestingScope { sample_id: String },
    #[error("sample '{sample_id}': invalid sha256 hash")]
    InvalidSha256 { sample_id: String },
    #[error("sample '{sample_id}': identifier must not contain filesystem path separators")]
    PathLeakage { sample_id: String },
    #[error("subject '{subject_id}': appears in both tune_60 and holdout_40 splits")]
    SubjectSplitLeakage { subject_id: String },
    #[error("sample '{sample_id}': requires at least 2 distinct annotators")]
    InsufficientAnnotators { sample_id: String },
    #[error("sample '{sample_id}': disagreement requires a 3rd independent adjudicator")]
    MissingAdjudicator { sample_id: String },
    #[error("sample '{sample_id}': must contain at least one face")]
    NoFaces { sample_id: String },
    #[error(
        "sample '{sample_id}' face {face_id}: monk_score {score} does not match group {group:?}"
    )]
    MonkMismatch {
        sample_id: String,
        face_id: u32,
        score: u8,
        group: MonkGroup,
    },
    #[error("sample '{sample_id}' face {face_id}: spot coordinates/radius out of bounds")]
    InvalidSpot { sample_id: String, face_id: u32 },
}

fn has_path_separator(value: &str) -> bool {
    value.contains('/') || value.contains('\\') || value.contains("..")
}

fn is_valid_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate_sample<'a>(
    sample: &'a SampleEntry,
    seen_samples: &mut HashSet<&'a str>,
    subject_splits: &mut HashMap<&'a str, Split>,
) -> Result<(), ManifestError> {
    if has_path_separator(&sample.sample_id)
        || has_path_separator(&sample.subject_id)
        || has_path_separator(&sample.release_id)
    {
        return Err(ManifestError::PathLeakage {
            sample_id: sample.sample_id.clone(),
        });
    }
    if !seen_samples.insert(sample.sample_id.as_str()) {
        return Err(ManifestError::DuplicateSampleId {
            sample_id: sample.sample_id.clone(),
        });
    }
    if sample.source_type == SourceType::UserPhoto {
        return Err(ManifestError::UserPhotoForbidden {
            sample_id: sample.sample_id.clone(),
        });
    }
    if sample.release_id.trim().is_empty() {
        return Err(ManifestError::MissingReleaseId {
            sample_id: sample.sample_id.clone(),
        });
    }
    if sample.release_status != ReleaseStatus::Active {
        return Err(ManifestError::InactiveRelease {
            sample_id: sample.sample_id.clone(),
            status: sample.release_status,
        });
    }
    if !sample.release_scopes.contains(&ReleaseScope::Testing) {
        return Err(ManifestError::MissingTestingScope {
            sample_id: sample.sample_id.clone(),
        });
    }
    if !is_valid_sha256(&sample.sha256) {
        return Err(ManifestError::InvalidSha256 {
            sample_id: sample.sample_id.clone(),
        });
    }
    if let Some(&prev_split) = subject_splits.get(sample.subject_id.as_str()) {
        if prev_split != sample.split {
            return Err(ManifestError::SubjectSplitLeakage {
                subject_id: sample.subject_id.clone(),
            });
        }
    } else {
        subject_splits.insert(sample.subject_id.as_str(), sample.split);
    }

    let distinct_annotators: HashSet<&str> = sample
        .annotators
        .iter()
        .map(|a| a.trim())
        .filter(|a| !a.is_empty())
        .collect();
    if distinct_annotators.len() < 2 {
        return Err(ManifestError::InsufficientAnnotators {
            sample_id: sample.sample_id.clone(),
        });
    }
    if sample.had_disagreement {
        let valid_adjudicator = sample
            .adjudicator
            .as_deref()
            .map(str::trim)
            .is_some_and(|adj| !adj.is_empty() && !distinct_annotators.contains(adj));
        if !valid_adjudicator {
            return Err(ManifestError::MissingAdjudicator {
                sample_id: sample.sample_id.clone(),
            });
        }
    }
    if sample.faces.is_empty() {
        return Err(ManifestError::NoFaces {
            sample_id: sample.sample_id.clone(),
        });
    }
    for face in &sample.faces {
        if MonkGroup::from_score(face.monk_score) != Some(face.monk_group) {
            return Err(ManifestError::MonkMismatch {
                sample_id: sample.sample_id.clone(),
                face_id: face.face_id,
                score: face.monk_score,
                group: face.monk_group,
            });
        }
        for spot in &face.spots {
            if !((0.0..=1.0).contains(&spot.x)
                && (0.0..=1.0).contains(&spot.y)
                && spot.r > 0.0
                && spot.r <= 0.1)
            {
                return Err(ManifestError::InvalidSpot {
                    sample_id: sample.sample_id.clone(),
                    face_id: face.face_id,
                });
            }
        }
    }
    Ok(())
}

/// Validates a SPEC-R02 blemish QA manifest and computes holdout coverage per `blemish-rules.md` §8.
///
/// # Errors
/// Returns [`ManifestError`] on any privacy, release, split-leakage, annotation, or schema violation.
pub fn validate_manifest(manifest: &BlemishManifest) -> Result<HoldoutCoverage, ManifestError> {
    if manifest.schema_version != 1 {
        return Err(ManifestError::UnsupportedSchemaVersion(
            manifest.schema_version,
        ));
    }
    if manifest.purpose != "qa_eval_only_no_v1_training" {
        return Err(ManifestError::InvalidPurpose(manifest.purpose.clone()));
    }

    let mut seen_samples = HashSet::with_capacity(manifest.samples.len());
    let mut subject_splits = HashMap::new();
    let mut holdout_images = 0usize;
    let mut holdout_valid_faces_by_monk: BTreeMap<MonkGroup, usize> =
        MonkGroup::ALL.into_iter().map(|g| (g, 0usize)).collect();

    for sample in &manifest.samples {
        validate_sample(sample, &mut seen_samples, &mut subject_splits)?;
        if sample.split == Split::Holdout40 {
            holdout_images += 1;
            for face in &sample.faces {
                if face.valid_metrics {
                    *holdout_valid_faces_by_monk
                        .entry(face.monk_group)
                        .or_insert(0) += 1;
                }
            }
        }
    }

    let insufficient_monk_groups: Vec<MonkGroup> = MonkGroup::ALL
        .into_iter()
        .filter(|g| {
            holdout_valid_faces_by_monk.get(g).copied().unwrap_or(0)
                < MIN_HOLDOUT_FACES_PER_MONK_GROUP
        })
        .collect();
    let total_images = manifest.samples.len();
    let meets_section8_minimums = total_images >= MIN_TOTAL_IMAGES
        && holdout_images >= MIN_HOLDOUT_IMAGES
        && insufficient_monk_groups.is_empty();

    Ok(HoldoutCoverage {
        total_images,
        holdout_images,
        holdout_valid_faces_by_monk,
        insufficient_monk_groups,
        meets_section8_minimums,
    })
}
