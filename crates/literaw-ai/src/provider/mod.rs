//! Which GPU or CPU a model runs on, and whether that GPU can be trusted (REQ-M02-11, REQ-M02-12).
#![deny(unsafe_code)]

mod blocklist;
pub mod dxgi;
mod health;

use std::{
    cmp::Reverse,
    panic::{AssertUnwindSafe, catch_unwind},
    thread,
};

use tokio_util::sync::CancellationToken;

pub use health::HealthFile;

use crate::runtime::{
    AiError, BlocklistRule, InferenceBackend, LockEntry, ModelIo, Precision, Provider,
    ProviderName, ResolvedModel, Session, TensorOwned, TensorView,
};
use health::{Key, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    /// Valid until Windows restarts.
    pub luid: u64,
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver_version: String,
    pub name: String,
    pub dedicated_vram_mb: u32,
    pub is_integrated: bool,
    /// WARP and the basic render driver; never used for AI.
    pub is_software: bool,
}

impl AdapterInfo {
    /// The LUID in a form that may leave the process (`luidHash` in `ipc-ai.md`).
    #[must_use]
    pub fn luid_hash(&self) -> String {
        blake3::hash(&self.luid.to_le_bytes()).to_hex()[..16].to_owned()
    }
}

/// Setting `ai.provider`. `Auto` and `Gpu` give the same order: only a model that passed the GPU
/// gate may leave the CPU (DEC-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserProviderPref {
    Auto,
    Gpu,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPrefs {
    pub pref: UserProviderPref,
    /// The pipeline's adapter or the one the user chose; `None` while neither is known.
    pub adapter_luid: Option<u64>,
    pub force_fp32: bool,
}

impl Default for ProviderPrefs {
    fn default() -> Self {
        Self {
            pref: UserProviderPref::Auto,
            adapter_luid: None,
            force_fp32: true,
        }
    }
}

#[derive(Debug)]
pub struct ProviderSelector {
    adapters: Vec<AdapterInfo>,
    health: HealthFile,
    cpu: Provider,
}

impl ProviderSelector {
    /// `adapters` comes from [`dxgi::adapters`]. Create it on first AI use, not at app start.
    #[must_use]
    pub fn new(adapters: Vec<AdapterInfo>, health: HealthFile) -> Self {
        Self {
            adapters,
            health,
            cpu: Provider::OrtCpu {
                threads: cpu_threads(),
            },
        }
    }

    #[must_use]
    pub fn adapters(&self) -> &[AdapterInfo] {
        &self.adapters
    }

    /// What to try, in order. The last one is always the CPU with fp32.
    #[must_use]
    pub fn candidates(
        &self,
        entry: &LockEntry,
        blocklist: &[BlocklistRule],
        prefs: &ProviderPrefs,
    ) -> Vec<(Provider, Precision)> {
        let mut gpus = Vec::new();
        if prefs.pref != UserProviderPref::Cpu && gpu_io(entry).is_some() {
            gpus.extend(self.adapters.iter().filter(|a| {
                !a.is_software && prefs.adapter_luid.is_none_or(|chosen| chosen == a.luid)
            }));
        }
        gpus.sort_by_key(|a| (a.is_integrated, Reverse(a.dedicated_vram_mb)));

        let has_fp16 = entry
            .files
            .iter()
            .any(|f| f.precision == Some(Precision::Fp16));
        let precisions: &[Precision] = if has_fp16 && !prefs.force_fp32 {
            &[Precision::Fp16, Precision::Fp32]
        } else {
            &[Precision::Fp32]
        };
        let mut out = Vec::new();
        for adapter in gpus {
            for &precision in precisions {
                let key = Key::new(adapter, entry, precision);
                if self.health.status(&key) != Some(Status::Bad)
                    && !blocklist::blocks(blocklist, adapter, entry, precision)
                {
                    let adapter_luid = adapter.luid;
                    out.push((Provider::DirectMl { adapter_luid }, precision));
                }
            }
        }
        out.push((self.cpu.clone(), Precision::Fp32));
        out
    }

    /// Opens a session on the first candidate that works. A GPU configuration that is new on this
    /// machine must first match the CPU on the canary input. `resolve` is
    /// `ModelRegistry::resolve` for this model.
    ///
    /// # Errors
    /// Fails if the fp32 file cannot be resolved or not even the CPU can load it.
    pub fn open(
        &self,
        backend: &dyn InferenceBackend,
        resolve: impl Fn(Precision) -> Result<ResolvedModel, AiError>,
        blocklist: &[BlocklistRule],
        prefs: &ProviderPrefs,
    ) -> Result<Box<dyn Session>, AiError> {
        let fp32 = resolve(Precision::Fp32)?;
        let entry = &*fp32.entry;
        let mut cpu: Option<Reference> = None;
        for (provider, precision) in self.candidates(entry, blocklist, prefs) {
            let (Some(adapter), Some(io)) = (self.adapter(&provider), gpu_io(entry)) else {
                break; // the CPU
            };
            let model = if precision == Precision::Fp32 {
                fp32.clone()
            } else {
                match resolve(precision) {
                    Ok(model) if model.file.precision == Some(precision) => model,
                    Ok(_) => continue, // not installed
                    Err(error) => {
                        tracing::warn!(model_id = %entry.id, %error, ?precision, "file skipped");
                        continue;
                    }
                }
            };
            let key = Key::new(adapter, entry, precision);
            let mut expected = None;
            if self.health.status(&key) != Some(Status::Ok) {
                let reference = match &mut cpu {
                    Some(reference) => reference,
                    None => cpu.insert(self.reference(backend, &fp32, io)?),
                };
                let Some(outputs) = &reference.outputs else {
                    break;
                };
                expected = Some(outputs);
                if let Err(error) = self.health.set(adapter, &key, Status::Pending, None) {
                    // A driver crash would go unnoticed and repeat on every start.
                    tracing::warn!(error = %error.kind(), "ai-health.json not written, GPU not used");
                    break;
                }
            }
            let tried = catch_unwind(AssertUnwindSafe(|| {
                let mut session = backend.load(&model, &provider, precision)?;
                let good = match expected {
                    Some(expected) => {
                        let outputs = run_canary(&mut *session, io)?;
                        matches(&outputs, expected, io.canary.tol_max_abs)
                    }
                    None => true,
                };
                Ok((session, good))
            }))
            .unwrap_or(Err(AiError::Panic));
            let reason = match &tried {
                Ok((_, true)) => None,
                Ok((_, false)) => Some("canary_mismatch"),
                Err(error) => {
                    tracing::warn!(model_id = %entry.id, %error, "GPU session failed");
                    Some(error.reason().unwrap_or("runtime"))
                }
            };
            if let Some(reason) = reason {
                self.mark_bad(entry, &provider, precision, reason);
            } else if let Ok((session, _)) = tried {
                if expected.is_some()
                    && let Err(error) = self.health.set(adapter, &key, Status::Ok, None)
                {
                    tracing::warn!(error = %error.kind(), "ai-health.json not written");
                }
                return Ok(session);
            }
        }
        match cpu {
            Some(reference) => Ok(reference.session),
            None => backend.load(&fp32, &self.cpu, Precision::Fp32),
        }
    }

    /// Never tries this GPU configuration again until the driver changes. Also for a run that
    /// failed later, next to `service::fallback`. The CPU cannot be marked.
    pub fn mark_bad(
        &self,
        entry: &LockEntry,
        provider: &Provider,
        precision: Precision,
        reason: &str,
    ) {
        let Some(adapter) = self.adapter(provider) else {
            return;
        };
        tracing::warn!(model_id = %entry.id, adapter = %adapter.name, ?precision, reason, "GPU configuration marked bad");
        let key = Key::new(adapter, entry, precision);
        if let Err(error) = self.health.set(adapter, &key, Status::Bad, Some(reason)) {
            tracing::warn!(error = %error.kind(), "ai-health.json not written");
        }
    }

    fn adapter(&self, provider: &Provider) -> Option<&AdapterInfo> {
        match provider {
            Provider::DirectMl { adapter_luid } => {
                self.adapters.iter().find(|a| a.luid == *adapter_luid)
            }
            Provider::OrtCpu { .. } => None,
        }
    }

    fn reference(
        &self,
        backend: &dyn InferenceBackend,
        fp32: &ResolvedModel,
        io: &ModelIo,
    ) -> Result<Reference, AiError> {
        let mut session = backend.load(fp32, &self.cpu, Precision::Fp32)?;
        let outputs = run_canary(&mut *session, io)
            .inspect_err(|error| {
                tracing::warn!(model_id = %fp32.entry.id, %error, "canary failed on the CPU, GPU not used");
            })
            .ok();
        Ok(Reference { session, outputs })
    }
}

/// The CPU session and its canary outputs, if the canary runs there at all.
struct Reference {
    session: Box<dyn Session>,
    outputs: Option<Vec<TensorOwned>>,
}

/// `<id>@<version>`, as in the health file and the blocklist.
fn model_key(entry: &LockEntry) -> String {
    format!("{}@{}", entry.id, entry.version)
}

/// `Some` if the model passed the GPU gate (DEC-052) and its canary input can be generated.
fn gpu_io(entry: &LockEntry) -> Option<&ModelIo> {
    let gated = entry.requirements.as_ref()?.providers.iter();
    let io = entry.io.as_ref()?;
    let fixed = io.inputs.iter().all(|t| t.shape.iter().all(|&d| d > 0));
    (gated.into_iter().any(|p| *p == ProviderName::DirectMl) && fixed).then_some(io)
}

/// Runs the inputs that `io.canary.seed` stands for: PCG32, uniform in 0..1.
fn run_canary(session: &mut dyn Session, io: &ModelIo) -> Result<Vec<TensorOwned>, AiError> {
    const STEP: u64 = 1_442_695_040_888_963_407;
    let next = |state: u64| {
        state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(STEP)
    };
    let mut state = next(STEP.wrapping_add(io.canary.seed));
    let mut random = || {
        let old = state;
        state = next(old);
        let bytes = (((old >> 18) ^ old) >> 27).to_le_bytes();
        let xorshifted = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let bits = xorshifted.rotate_right((old >> 59) as u32);
        f32::from_bits(0x3f80_0000 | bits >> 9) - 1.0
    };
    let data: Vec<Vec<f32>> = io
        .inputs
        .iter()
        .map(|t| {
            (0..t.shape.iter().product())
                .map(|_: i64| random())
                .collect()
        })
        .collect();
    let views: Vec<TensorView<'_>> = io
        .inputs
        .iter()
        .zip(&data)
        .map(|(t, data)| TensorView {
            name: &t.name,
            shape: &t.shape,
            data,
        })
        .collect();
    session.run(&views, &CancellationToken::new())
}

/// Same outputs with every value within `tolerance`. NaN never matches.
fn matches(got: &[TensorOwned], expected: &[TensorOwned], tolerance: f32) -> bool {
    got.len() == expected.len()
        && got.iter().zip(expected).all(|(a, b)| {
            a.shape == b.shape
                && a.data.len() == b.data.len()
                && a.data
                    .iter()
                    .zip(&b.data)
                    .all(|(x, y)| (x - y).abs() <= tolerance)
        })
}

/// REQ-M02-18: one physical core stays free for the UI.
// shortcut: outside Windows (dev only) this counts logical cores; read sysfs if that ever ships.
pub(crate) fn cpu_threads() -> u16 {
    let cores = dxgi::physical_cores()
        .or_else(|| thread::available_parallelism().ok().map(usize::from))
        .unwrap_or(1);
    u16::try_from(cores.saturating_sub(1).clamp(1, 8)).unwrap_or(1)
}
