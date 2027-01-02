//! Machine gate of one candidate over an image set (contracts/bap-lite-protocol.md §1-2).
use literaw_core::{
    graph::SourceColor,
    params::{DevelopParams, SourceKind},
    pyramid::LinearImage,
};
use literaw_preset::PresetFile;

use super::{
    metrics::{Group, Status, face_status, run_status},
    render::{GateError, RenderProbe, apply_amount, compare},
};

const MIN_PORTRAITS: usize = 40;
const MIN_PORTRAITS_PER_GROUP: usize = 8;
const MIN_BACKGROUNDS: usize = 10;

pub struct Face {
    /// Index of the DEC-031 Monk group: 3-4, 5, 6, 7-8.
    pub monk_group: usize,
    /// M04 skin mask of this face, one entry per source pixel.
    pub skin: Vec<bool>,
}

/// An image without faces counts as a background image.
pub struct GateImage {
    pub source: LinearImage,
    pub color: SourceColor,
    pub faces: Vec<Face>,
}

#[derive(Debug, PartialEq)]
pub struct AmountResult {
    pub amount: u8,
    /// `(faces, passing faces)` per Monk group.
    pub groups: [Group; 4],
    pub status: Status,
}

/// Measures both Amounts. Takes an iterator so that only one full frame is in memory.
///
/// # Errors
/// [`GateError`] when the renderer cannot execute the whole candidate: it then stays pending.
pub fn measure_candidate(
    file: &PresetFile,
    images: impl IntoIterator<Item = GateImage>,
) -> Result<[AmountResult; 2], GateError> {
    let cast = file.tags.iter().any(|t| t == "intentional_cast");
    let corporate = file.context.iter().any(|c| c == "corporate");
    let amounts = [file.amount_default, 150];
    let baseline = DevelopParams::defaults_for(SourceKind::Raw);
    // Opt-in recipes always fail here until N15 renders them (T-R03-13). After that, measure the
    // path without the recipe too.
    let params = [
        apply_amount(file, &baseline, amounts[0], true)?,
        apply_amount(file, &baseline, amounts[1], true)?,
    ];
    let mut groups = [[(0, 0); 4]; 2];
    let mut backgrounds = [Vec::new(), Vec::new()];
    let (mut portraits, mut per_group) = (0, [0; 4]);
    let mut measured = true;
    for image in images {
        let mut probe = RenderProbe::new(&image.source, image.color)?;
        let before = probe.render(&baseline)?;
        portraits += usize::from(!image.faces.is_empty());
        for (group, count) in per_group.iter_mut().enumerate() {
            *count += usize::from(image.faces.iter().any(|f| f.monk_group == group));
        }
        for (i, params) in params.iter().enumerate() {
            let pair = compare(&before, &probe.render(params)?)?;
            if image.faces.is_empty() {
                backgrounds[i].push(pair.background_status());
            }
            for face in &image.faces {
                let (Some(metrics), Some(group)) =
                    (pair.face(&face.skin), groups[i].get_mut(face.monk_group))
                else {
                    measured = false;
                    continue;
                };
                group.0 += 1;
                group.1 += usize::from(face_status(metrics, cast, corporate) == Status::Pass);
            }
        }
    }
    let complete = measured
        && portraits >= MIN_PORTRAITS
        && per_group.iter().all(|&n| n >= MIN_PORTRAITS_PER_GROUP)
        && backgrounds[0].len() >= MIN_BACKGROUNDS;
    Ok([0, 1].map(|i| AmountResult {
        amount: amounts[i],
        groups: groups[i],
        status: run_status(groups[i], &backgrounds[i], complete),
    }))
}
