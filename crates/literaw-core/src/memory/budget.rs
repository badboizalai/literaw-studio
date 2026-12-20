//! Budget formulas; numbers mirror `contracts/memory-budget.json` (checked by test).

use super::MachineInfo;
use crate::graph::CacheBudget;

const VRAM_EXPORT_PEAK: u64 = 483_183_820;
const L0_MAX_TILES: u16 = 64;
const MAX_SESSIONS: u8 = 3;
const SINGLE_SESSION_BELOW_RAM: u64 = 12 << 30;
/// `(megapixels, bytes)` anchors of the RAM working target.
const RAM_WORKING: [(f32, u64); 3] = [
    (24.0, 838_860_800),
    (61.0, 1_610_612_736),
    (102.0, 1_932_735_283),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryBudget {
    pub vram_preview: u64,
    pub vram_export_peak: u64,
    pub ram_working: u64,
    pub node_cache_cpu: u64,
    /// 512² L0 tiles.
    pub l0_tile_cache_tiles: u16,
    /// Effective value: 1 below 12 GiB of RAM, whatever the setting (Q-P11-06).
    pub max_sessions: u8,
}

/// Budget for the open image of `megapixels` (REQ-P11-10).
#[must_use]
pub fn compute_budget(m: &MachineInfo, megapixels: f32, settings_max_sessions: u8) -> MemoryBudget {
    let cache = CacheBudget::detect(Some(m.vram_dedicated), m.uma, m.ram_available);
    MemoryBudget {
        vram_preview: cache.gpu_bytes.saturating_sub(m.ai_resident_vram),
        vram_export_peak: VRAM_EXPORT_PEAK,
        ram_working: ram_working(megapixels),
        node_cache_cpu: cache.cpu_bytes,
        l0_tile_cache_tiles: L0_MAX_TILES,
        max_sessions: if m.ram_total < SINGLE_SESSION_BELOW_RAM {
            1
        } else {
            settings_max_sessions.clamp(1, MAX_SESSIONS)
        },
    }
}

/// Linear between the anchors, flat outside them; NaN gets the largest target.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn ram_working(megapixels: f32) -> u64 {
    let (mut lo_mp, mut lo) = RAM_WORKING[0];
    if megapixels <= lo_mp {
        return lo;
    }
    for (hi_mp, hi) in RAM_WORKING {
        if megapixels <= hi_mp {
            let t = f64::from((megapixels - lo_mp) / (hi_mp - lo_mp));
            return lo + ((hi - lo) as f64 * t) as u64;
        }
        (lo_mp, lo) = (hi_mp, hi);
    }
    lo
}
