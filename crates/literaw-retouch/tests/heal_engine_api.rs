//! SPEC-M06 T-M06-08 — the shared `HealEngine` API returns the bytes of the M06 functions.
#![allow(clippy::float_cmp)] // Offsets are whole pixels and must match exactly.

use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, CpuHealEngine, HealEngine, HealError, PoissonParams,
    RoiAlpha, RoiImage, SourcePickParams, clone, inpaint_classic, noise_match, poisson,
    source_pick,
};

const OP: &str = "01JGB2Q9Z6M8T4V7X1C3E5H9KN";
const SIDE: u16 = 96;

struct Token(bool);

impl CancelToken for Token {
    fn is_cancelled(&self) -> bool {
        self.0
    }
}

fn input() -> (RoiImage, RoiAlpha) {
    let (mut px, mut a) = (Vec::new(), Vec::new());
    for y in 0..SIDE {
        for x in 0..SIDE {
            let seed = f32::from(x) * 12.9898 + f32::from(y) * 78.233;
            let grain = (seed.sin() * 43758.547).fract().abs() / 10.0;
            px.extend([0.2 + grain, 0.3 + f32::from(x) / 400.0, 0.1 + grain]);
            let (dx, dy) = (f32::from(x) - 48.0, f32::from(y) - 48.0);
            a.push((7.0 - dx.hypot(dy)).clamp(0.0, 1.0));
        }
    }
    let (w, h) = (u32::from(SIDE), u32::from(SIDE));
    (RoiImage { w, h, px }, RoiAlpha { w, h, a })
}

fn bits(img: &RoiImage) -> (u32, u32, Vec<u32>) {
    (img.w, img.h, img.px.iter().map(|v| v.to_bits()).collect())
}

// TC-UNIT-HEAL-007
#[test]
fn engine_matches_m06_functions_bit_for_bit() -> Result<(), HealError> {
    let (img, alpha) = input();
    let engine: &dyn HealEngine = &CpuHealEngine;
    let run = Token(false);
    let pick = SourcePickParams {
        op_id: OP,
        center_px: [48.0, 48.0],
        radius_px: 7.0,
        forbidden: None,
    };
    let offset = engine.pick_source(&img, &pick, &run)?;
    assert_eq!(offset, source_pick::pick_source(&img, &pick, &run)?);

    assert_eq!(
        bits(&HealEngine::clone(engine, &img, &alpha, offset)?),
        bits(&clone::clone(&img, &alpha, offset)?)
    );

    let limits = PoissonParams::default();
    let healed = engine.heal(&img, &alpha, offset, &limits, &run)?;
    let (direct, _) = poisson::heal(&img, &alpha, offset, &limits, &run)?;
    assert_eq!(bits(&healed), bits(&direct));
    assert_ne!(bits(&healed), bits(&img));

    let params = ClassicInpaintParams::default();
    let removed = engine.remove_classic(&img, &alpha, OP, &params, &run)?;
    let (filled, _) = inpaint_classic::remove_classic(&img, &alpha, None, OP, &params, &run)?;
    let grained = noise_match::match_noise(&filled, &alpha, OP)?;
    assert_eq!(bits(&removed), bits(&grained));
    Ok(())
}

// TC-UNIT-HEAL-007
#[test]
fn engine_passes_cancellation_through() {
    let (img, alpha) = input();
    let stop = Token(true);
    let offset = [20.0, 0.0];
    let heal = CpuHealEngine.heal(&img, &alpha, offset, &PoissonParams::default(), &stop);
    assert_eq!(heal, Err(HealError::Cancelled));
    let params = ClassicInpaintParams::default();
    let removed = CpuHealEngine.remove_classic(&img, &alpha, OP, &params, &stop);
    assert_eq!(removed, Err(HealError::Cancelled));
}
