//! SPEC-L03 — N16 effects: glow → halation → vignette → grain (contracts/effects-math.md).
pub mod coords;
pub mod cpu_ref;
pub mod global;

use std::sync::{Arc, Mutex, PoisonError};

use literaw_gpu::nodes::effects::{EffectsLightStage, EffectsStage, EffectsUniform, GrainUniform};

use crate::geom::GeomMap;
use crate::nodes::tone::Y_REC2020;
use crate::params::{Effects, GlowMode};

use self::coords::{VIEW_COORD_GRID, ViewCoordMap};
use self::cpu_ref::GrainField;

const HALATION_TINT: [f32; 3] = [1.00, 0.35, 0.08];

pub(crate) fn has_pixel_effects(effects: &Effects) -> bool {
    effects.grain.amount != 0 || effects.vignette.amount != 0
}

pub(crate) fn has_light_effects(effects: &Effects) -> bool {
    effects.glow.amount != 0 || effects.halation.amount != 0
}

#[derive(Default)]
pub(crate) struct ViewCache(Mutex<Option<([u8; 32], Arc<ViewCoordMap>)>>);

pub(crate) struct EffectsView {
    pub coords: Arc<ViewCoordMap>,
    pub source_size: (u32, u32),
    pub view_size: (u32, u32),
    pub resize_scale: f64,
    pub key: [u8; 32],
}

impl ViewCache {
    /// Reuse the most recent grid across slider changes, tiles and pyramid levels.
    pub(crate) fn resolve(&self, map: &GeomMap, resize_scale: f64) -> EffectsView {
        let key = ViewCoordMap::key(map);
        let mut cached = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let coords = match cached.as_ref() {
            Some((cached_key, coords)) if *cached_key == key => Arc::clone(coords),
            _ => {
                let coords = Arc::new(ViewCoordMap::new(map));
                *cached = Some((key, Arc::clone(&coords)));
                coords
            }
        };
        EffectsView {
            coords,
            source_size: map.src_size,
            view_size: map.out_size,
            resize_scale,
            key,
        }
    }
}

impl EffectsView {
    #[allow(clippy::cast_precision_loss)] // Match the f32 RG32 grid.
    pub(crate) fn gpu_stage(
        &self,
        effects: &Effects,
        hash: &str,
        level: u8,
        light: Option<EffectsLightStage>,
    ) -> Option<EffectsStage> {
        let need_pixel = has_pixel_effects(effects);
        // A marked cell needs the exact inverse distortion on CPU (only for V-dependent effects).
        if need_pixel && self.coords.data.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let grain = GrainField::resolve(
            &effects.grain,
            hash,
            self.view_size,
            level,
            self.resize_scale,
        );
        let view_size_px = self.coords.view_size_px;
        let vignette = &effects.vignette;
        let unit = |value| f32::from(value) / 100.0;
        let roundness = unit(vignette.roundness);
        let long_edge = view_size_px[0].max(view_size_px[1]);
        let grid_span = ((VIEW_COORD_GRID - 1) << level) as f32;
        let px_step = (1_u32 << level) as f32;

        let glow_on = light.is_some() && effects.glow.amount != 0;
        let hal_on = light.is_some() && effects.halation.amount != 0;
        let tint_y = HALATION_TINT[0] * Y_REC2020[0]
            + HALATION_TINT[1] * Y_REC2020[1]
            + HALATION_TINT[2] * Y_REC2020[2];
        let hal_scale = 1.5 * unit(effects.halation.amount) / tint_y;
        let glow_gain = match effects.glow.mode {
            GlowMode::Bloom => 0.6 * unit(effects.glow.amount),
            GlowMode::Orton => 0.5 * unit(effects.glow.amount),
        };

        Some(EffectsStage {
            uniform: EffectsUniform {
                grain: grain
                    .as_ref()
                    .map_or_else(GrainUniform::default, |grain| GrainUniform {
                        seed: grain.seed,
                        sample_count: grain.sample_count,
                        frequency: grain.frequency,
                        amplitude: grain.amplitude,
                        octave_weights: grain.octave_weights,
                        sample_step: grain.sample_step,
                        sample_weights: grain.sample_weights,
                        padding: [0; 2],
                    }),
                view_size_px,
                vignette_s: view_size_px
                    .map(|size| 1.0 + roundness.max(0.0) * (size / long_edge - 1.0)),
                vignette_shape: [
                    2.0 - 6.0 * roundness.min(0.0),
                    0.35 + 0.9 * unit(vignette.midpoint),
                    0.05 + 1.15 * unit(vignette.feather),
                    unit(vignette.amount),
                ],
                vignette_h: unit(vignette.highlights),
                enable_mask: u32::from(glow_on)
                    | (u32::from(hal_on) << 1)
                    | (u32::from(vignette.amount != 0) << 2)
                    | (u32::from(grain.is_some()) << 3),
                grid_scale: [self.source_size.0, self.source_size.1]
                    .map(|size| grid_span / size as f32),
                uv_origin: [0.0, 0.0],
                uv_scale: [self.source_size.0, self.source_size.1]
                    .map(|size| px_step / size as f32),
                halation_tint: [
                    hal_scale * HALATION_TINT[0],
                    hal_scale * HALATION_TINT[1],
                    hal_scale * HALATION_TINT[2],
                    0.0,
                ],
                glow_gain,
                glow_mode: u32::from(matches!(effects.glow.mode, GlowMode::Orton)),
                padding: [0; 2],
            },
            grid: if need_pixel {
                self.coords.data.as_slice().into()
            } else {
                Arc::from([])
            },
            light,
        })
    }
}
