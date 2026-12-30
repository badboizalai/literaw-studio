//! GPU IPC commands (SPEC-U09 T-U09-05, `contracts/ipc-settings.md` §1).

use super::ai::AiState;
use super::error::{ErrorCode, IpcError};
use super::guard::{IpcResult, ipc_guard};
use super::jobs::{JobId, JobRegistry};
use super::version::SessionRegistry;
use crate::gpu_switch::{GpuSwitchState, SwitchContext, start_switch};
use literaw_core::memory::MachineInfo;
use literaw_core::pyramid::level::GpuTier as CoreTier;
use literaw_core::settings::{GpuBackend, SettingsStore};
use literaw_gpu::adapters::{self, AdapterEntry, Api, Tier};
use literaw_io::sidecar::SidecarWriter;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::{Arc, OnceLock};

/// NFR-025 tier as sent to the UI.
#[derive(Serialize, Deserialize, Type, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTier {
    A,
    B,
    C,
}

/// One row of the adapter list (`contracts/settings_types.rs`).
#[derive(Serialize, Deserialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapter {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub vram_mb: u32,
    pub integrated: bool,
    pub backends: Vec<GpuBackend>,
    pub tier: Option<GpuTier>,
    pub driver_version: Option<String>,
    pub blocked_reason: Option<String>,
    pub in_use: bool,
}

const MIB: u64 = 1 << 20;

fn tier_dto(t: Tier) -> (GpuTier, CoreTier) {
    match t {
        Tier::A => (GpuTier::A, CoreTier::A),
        Tier::B => (GpuTier::B, CoreTier::B),
        Tier::C => (GpuTier::C, CoreTier::C),
    }
}

pub(crate) fn core_tier(t: Tier) -> CoreTier {
    tier_dto(t).1
}

/// Dedicated VRAM; 0 for WARP and integrated GPUs.
pub(crate) fn vram_mb(e: &AdapterEntry) -> u32 {
    if e.id == adapters::WARP_ID {
        return 0;
    }
    let m = MachineInfo::detect(e.vendor_id, e.device_id, e.integrated, core_tier(e.tier));
    u32::try_from(m.vram_dedicated / MIB).unwrap_or(u32::MAX)
}

fn to_dto(e: &AdapterEntry) -> GpuAdapter {
    let (tier, _) = tier_dto(e.tier);
    GpuAdapter {
        id: e.id.clone(),
        name: e.name.clone(),
        vendor: e.vendor.clone(),
        vram_mb: vram_mb(e),
        integrated: e.integrated,
        backends: e
            .backends
            .iter()
            .map(|b| match b {
                Api::Dx12 => GpuBackend::Dx12,
                Api::Vulkan => GpuBackend::Vulkan,
                Api::Warp => GpuBackend::Warp,
            })
            .collect(),
        tier: Some(tier),
        driver_version: e.driver_version.clone(),
        blocked_reason: e.blocked_reason.clone(),
        in_use: false,
    }
}

/// Adapters with VRAM resolved, computed once per process (≤ 200 ms afterwards).
fn base_rows() -> &'static [GpuAdapter] {
    static ROWS: OnceLock<Vec<GpuAdapter>> = OnceLock::new();
    ROWS.get_or_init(|| adapters::list_adapters().iter().map(to_dto).collect())
}

/// Lists every adapter (including the WARP row) and marks the one in use.
///
/// # Errors
/// Returns `E_UNKNOWN` if enumeration panics or its worker is lost.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn gpu_list_adapters(
    store: tauri::State<'_, Arc<SettingsStore>>,
) -> IpcResult<Vec<GpuAdapter>> {
    let selected = store.get().gpu.adapter;
    ipc_guard("gpu_list_adapters", move || async move {
        tauri::async_runtime::spawn_blocking(move || {
            let entries = adapters::list_adapters();
            let in_use = adapters::pick_in_use(entries, &selected);
            let mut rows = base_rows().to_vec();
            if let Some(row) = in_use.and_then(|i| rows.get_mut(i)) {
                row.in_use = true;
            }
            rows
        })
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))
    })
    .await
}

/// Moves the pipeline to another adapter or backend without a restart (job `gpu.switch`).
///
/// # Errors
/// As [`start_switch`]; failures of the switch itself arrive as `job://failed`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub async fn gpu_select(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<GpuSwitchState>>,
    settings: tauri::State<'_, Arc<SettingsStore>>,
    sessions: tauri::State<'_, SessionRegistry>,
    writer: tauri::State<'_, Arc<SidecarWriter>>,
    ai: tauri::State<'_, Arc<AiState>>,
    jobs: tauri::State<'_, JobRegistry>,
    adapter_id: String,
    backend: GpuBackend,
) -> IpcResult<JobId> {
    let ctx = SwitchContext {
        state: Arc::clone(state.inner()),
        settings: Arc::clone(settings.inner()),
        sessions: sessions.inner().clone(),
        writer: Arc::clone(writer.inner()),
        ai: Some(Arc::clone(ai.inner())),
        jobs: jobs.inner().clone(),
        events: Arc::new(app),
    };
    ipc_guard("gpu_select", move || async move {
        tauri::async_runtime::spawn_blocking(move || start_switch(ctx, adapter_id, backend))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}
