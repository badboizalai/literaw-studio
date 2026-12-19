//! O2 WinML backend & probe (`Windows.AI.MachineLearning` WinRT via `windows` crate, feature `winml`).
//! Covers SPEC-F03 T-F03-05 / REQ-F03-07 / AC-F03-07 / SQ3 / TC-INT-SPKAI-005.
use serde::Serialize;

use crate::sysinfo::{AdapterInfo, SystemInfo};

/// Requested `Windows.AI.MachineLearning.LearningModelDeviceKind` for O2 WinML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinMlDevicePref {
    /// `LearningModelDeviceKind::DirectXHighPerformance` (prefers dGPU / DirectML).
    DirectXHighPerformance,
    /// `LearningModelDeviceKind::DirectXMinPower` (prefers iGPU / DirectML).
    DirectXMinPower,
    /// `LearningModelDeviceKind::DirectX` (default DirectX adapter / DirectML).
    DirectX,
    /// `LearningModelDeviceKind::Default` (WinML default — CPU).
    Default,
    /// `LearningModelDeviceKind::Cpu` (explicit CPU EP).
    Cpu,
}

impl WinMlDevicePref {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "dgpu" | "high-perf" | "high_perf" | "directx-high-performance" => {
                Some(Self::DirectXHighPerformance)
            }
            "igpu" | "min-power" | "min_power" | "directx-min-power" => Some(Self::DirectXMinPower),
            "directx" | "dx" => Some(Self::DirectX),
            "default" => Some(Self::Default),
            "cpu" => Some(Self::Cpu),
            _ => None,
        }
    }

    pub fn from_env() -> Self {
        std::env::var("SPIKE_WINML_DEVICE")
            .ok()
            .and_then(|v| Self::parse(&v))
            .unwrap_or(Self::DirectXHighPerformance)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::DirectXHighPerformance => "DirectXHighPerformance",
            Self::DirectXMinPower => "DirectXMinPower",
            Self::DirectX => "DirectX",
            Self::Default => "Default",
            Self::Cpu => "Cpu",
        }
    }

    pub fn is_gpu(self) -> bool {
        matches!(
            self,
            Self::DirectXHighPerformance | Self::DirectXMinPower | Self::DirectX
        )
    }

    pub fn all() -> [Self; 5] {
        [
            Self::DirectXHighPerformance,
            Self::DirectXMinPower,
            Self::DirectX,
            Self::Default,
            Self::Cpu,
        ]
    }
}

/// Formats a WinRT `DisplayAdapterId` (`LowPart`, `HighPart`) to match DXGI `AdapterInfo::luid`.
pub fn format_luid(low_part: u32, high_part: i32) -> String {
    format!("0x{:08x}{:08x}", high_part.cast_unsigned(), low_part)
}

/// Resolves a WinML adapter LUID against the enumerated DXGI adapter table.
pub fn match_adapter_by_luid<'a>(
    adapters: &'a [AdapterInfo],
    luid: &str,
) -> Option<&'a AdapterInfo> {
    adapters.iter().find(|a| a.luid.eq_ignore_ascii_case(luid))
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceProbe {
    pub kind: String,
    pub created: bool,
    pub adapter_luid: Option<String>,
    pub matched_adapter: Option<String>,
    pub matched_adapter_index: Option<u32>,
    pub dedicated_vram_mb: Option<f64>,
    pub inferred_ep: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedModuleInfo {
    pub name: String,
    pub loaded: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WinMlProbeReport {
    pub call_path: String,
    pub os: String,
    pub os_build: String,
    pub cpu: String,
    pub ram_gb: f64,
    pub devices: Vec<DeviceProbe>,
    pub loaded_modules: Vec<LoadedModuleInfo>,
}

/// Metadata captured when opening a WinML session (actual GPU LUID + provider label).
#[derive(Debug, Clone)]
pub struct WinMlSessionMeta {
    pub device_kind: WinMlDevicePref,
    pub provider_label: String,
    pub adapter_luid: Option<String>,
    pub matched_adapter: Option<AdapterInfo>,
    pub loaded_modules: Vec<LoadedModuleInfo>,
}

#[cfg(windows)]
mod platform {
    use std::{path::Path, sync::OnceLock};

    use windows::{
        AI::MachineLearning::{
            LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
            LearningModelSession, TensorFloat,
        },
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            System::{
                LibraryLoader::{GetModuleFileNameW, GetModuleHandleW},
                WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
            },
        },
        core::{HSTRING, Interface, PCWSTR},
    };

    use super::{
        DeviceProbe, LoadedModuleInfo, WinMlDevicePref, WinMlProbeReport, WinMlSessionMeta,
        format_luid, match_adapter_by_luid,
    };
    use crate::{
        AiError,
        backend::{Session, check_finite},
        sysinfo,
    };

    static WINRT_INIT: OnceLock<Result<(), String>> = OnceLock::new();

    fn init_winrt() -> Result<(), AiError> {
        let res = WINRT_INIT.get_or_init(|| {
            // SAFETY: `RoInitialize(RO_INIT_MULTITHREADED)` initializes WinRT on the calling
            // thread with no borrowed pointers; `RPC_E_CHANGED_MODE` means COM/WinRT is already
            // initialized in another apartment and WinRT calls remain valid.
            match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                Ok(()) => Ok(()),
                Err(e) if e.code() == RPC_E_CHANGED_MODE => Ok(()),
                Err(e) => Err(format!("RoInitialize failed: {e}")),
            }
        });
        match res {
            Ok(()) => Ok(()),
            Err(msg) => Err(AiError::ProviderUnavailable(msg.clone())),
        }
    }

    fn rt<E: std::fmt::Display>(e: E) -> AiError {
        AiError::Runtime(e.to_string())
    }

    fn to_winrt_kind(pref: WinMlDevicePref) -> LearningModelDeviceKind {
        match pref {
            WinMlDevicePref::DirectXHighPerformance => {
                LearningModelDeviceKind::DirectXHighPerformance
            }
            WinMlDevicePref::DirectXMinPower => LearningModelDeviceKind::DirectXMinPower,
            WinMlDevicePref::DirectX => LearningModelDeviceKind::DirectX,
            WinMlDevicePref::Default => LearningModelDeviceKind::Default,
            WinMlDevicePref::Cpu => LearningModelDeviceKind::Cpu,
        }
    }

    pub fn inspect_loaded_modules() -> Vec<LoadedModuleInfo> {
        const WATCH: &[&str] = &[
            "Windows.AI.MachineLearning.dll",
            "winml.dll",
            "onnxruntime.dll",
            "directml.dll",
            "Microsoft.Windows.AI.MachineLearning.dll",
        ];
        WATCH
            .iter()
            .map(|&name| {
                let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
                // SAFETY: `wide` is a NUL-terminated UTF-16 module name; `GetModuleHandleW` does
                // not increment the refcount or mutate Rust memory.
                match unsafe { GetModuleHandleW(PCWSTR(wide.as_ptr())) } {
                    Ok(hmod) => {
                        let mut buf = [0_u16; 512];
                        // SAFETY: `hmod` is a valid module handle loaded in the current process
                        // and `buf` is a writable UTF-16 slice.
                        let len = unsafe { GetModuleFileNameW(Some(hmod), &mut buf) } as usize;
                        let path = if len > 0 {
                            Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
                        } else {
                            None
                        };
                        LoadedModuleInfo {
                            name: name.to_owned(),
                            loaded: true,
                            path,
                        }
                    }
                    Err(_) => LoadedModuleInfo {
                        name: name.to_owned(),
                        loaded: false,
                        path: None,
                    },
                }
            })
            .collect()
    }

    fn probe_device_kind(pref: WinMlDevicePref, adapters: &[sysinfo::AdapterInfo]) -> DeviceProbe {
        match LearningModelDevice::Create(to_winrt_kind(pref)) {
            Ok(dev) => {
                let luid = dev.AdapterId().ok().and_then(|id| {
                    if id.LowPart == 0 && id.HighPart == 0 {
                        None
                    } else {
                        Some(format_luid(id.LowPart, id.HighPart))
                    }
                });
                let matched = luid
                    .as_deref()
                    .and_then(|l| match_adapter_by_luid(adapters, l));
                let inferred_ep = if pref.is_gpu() && luid.is_some() {
                    "WinML DirectML (inbox DirectML.dll + inbox onnxruntime.dll)".to_owned()
                } else {
                    "WinML CPU (inbox onnxruntime.dll CPU EP)".to_owned()
                };
                DeviceProbe {
                    kind: pref.label().to_owned(),
                    created: true,
                    adapter_luid: luid,
                    matched_adapter: matched.map(|a| a.name.clone()),
                    matched_adapter_index: matched.map(|a| a.index),
                    dedicated_vram_mb: matched.map(|a| a.dedicated_vram_mb),
                    inferred_ep,
                    error: None,
                }
            }
            Err(e) => DeviceProbe {
                kind: pref.label().to_owned(),
                created: false,
                adapter_luid: None,
                matched_adapter: None,
                matched_adapter_index: None,
                dedicated_vram_mb: None,
                inferred_ep: "unavailable".to_owned(),
                error: Some(e.to_string()),
            },
        }
    }

    pub fn probe() -> Result<WinMlProbeReport, AiError> {
        init_winrt()?;
        let sys = sysinfo::system_info();
        let adapters = sysinfo::enumerate_dxgi_adapters();
        let devices = WinMlDevicePref::all()
            .into_iter()
            .map(|pref| probe_device_kind(pref, &adapters))
            .collect();
        let loaded_modules = inspect_loaded_modules();
        Ok(WinMlProbeReport {
            call_path: "windows-0.62 WinRT Windows::AI::MachineLearning (inbox OS)".into(),
            os: sys.os,
            os_build: sys.os_build,
            cpu: sys.cpu,
            ram_gb: sys.ram_gb,
            devices,
            loaded_modules,
        })
    }

    struct WinMlSession {
        session: LearningModelSession,
        input_name: HSTRING,
        output_names: Vec<HSTRING>,
        provider_label: String,
    }

    impl Session for WinMlSession {
        fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
            let dims: [i64; 4] = [
                shape[0] as i64,
                shape[1] as i64,
                shape[2] as i64,
                shape[3] as i64,
            ];
            let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&dims, input).map_err(rt)?;
            let binding = LearningModelBinding::CreateFromSession(&self.session).map_err(rt)?;
            binding.Bind(&self.input_name, &tensor).map_err(rt)?;
            let eval = self
                .session
                .Evaluate(&binding, &HSTRING::new())
                .map_err(rt)?;
            if !eval.Succeeded().map_err(rt)? {
                let code = eval.ErrorStatus().unwrap_or(-1);
                return Err(AiError::Runtime(format!(
                    "WinML Evaluate returned Succeeded=false (ErrorStatus={code})"
                )));
            }
            let outputs = eval.Outputs().map_err(rt)?;
            let mut out_vecs = Vec::with_capacity(self.output_names.len());
            for name in &self.output_names {
                let obj = outputs.Lookup(name).map_err(rt)?;
                let tf: TensorFloat = obj.cast().map_err(rt)?;
                let view = tf.GetAsVectorView().map_err(rt)?;
                let len = view.Size().map_err(rt)? as usize;
                let mut buf = vec![0.0_f32; len];
                let read = view.GetMany(0, &mut buf).map_err(rt)? as usize;
                buf.truncate(read);
                out_vecs.push(buf);
            }
            check_finite(&out_vecs)?;
            Ok(out_vecs)
        }

        fn provider(&self) -> String {
            self.provider_label.clone()
        }
    }

    pub fn load_winml(
        model_path: &Path,
        pref: WinMlDevicePref,
    ) -> Result<(Box<dyn Session>, WinMlSessionMeta), AiError> {
        init_winrt()?;
        if pref.is_gpu() && std::env::var_os("SPIKE_FORCE_GPU_FAIL").is_some_and(|v| v == "1") {
            return Err(AiError::ProviderUnavailable(
                "SPIKE_FORCE_GPU_FAIL=1".into(),
            ));
        }
        let path_str = model_path.to_string_lossy();
        let model = LearningModel::LoadFromFilePath(&HSTRING::from(path_str.as_ref()))
            .map_err(|e| AiError::Runtime(format!("LearningModel::LoadFromFilePath: {e}")))?;

        let in_feats = model.InputFeatures().map_err(rt)?;
        if in_feats.Size().map_err(rt)? == 0 {
            return Err(AiError::Runtime("WinML model has no input features".into()));
        }
        let input_name = in_feats.GetAt(0).map_err(rt)?.Name().map_err(rt)?;

        let out_feats = model.OutputFeatures().map_err(rt)?;
        let out_count = out_feats.Size().map_err(rt)?;
        let mut output_names = Vec::with_capacity(out_count as usize);
        for i in 0..out_count {
            output_names.push(out_feats.GetAt(i).map_err(rt)?.Name().map_err(rt)?);
        }

        let device = LearningModelDevice::Create(to_winrt_kind(pref))
            .map_err(|e| AiError::ProviderUnavailable(format!("LearningModelDevice: {e}")))?;
        let adapters = sysinfo::enumerate_dxgi_adapters();
        let adapter_luid = device.AdapterId().ok().and_then(|id| {
            if id.LowPart == 0 && id.HighPart == 0 {
                None
            } else {
                Some(format_luid(id.LowPart, id.HighPart))
            }
        });
        let matched_adapter = adapter_luid
            .as_deref()
            .and_then(|l| match_adapter_by_luid(&adapters, l))
            .cloned();

        let session =
            LearningModelSession::CreateFromModelOnDevice(&model, &device).map_err(|e| {
                AiError::Runtime(format!(
                    "LearningModelSession::CreateFromModelOnDevice: {e}"
                ))
            })?;

        let provider_label = if pref.is_gpu() {
            match &matched_adapter {
                Some(a) => format!("WinML-{} (DirectML: {})", pref.label(), a.name),
                None => format!("WinML-{} (DirectML)", pref.label()),
            }
        } else {
            format!("WinML-{} (CPU)", pref.label())
        };
        let loaded_modules = inspect_loaded_modules();

        let meta = WinMlSessionMeta {
            device_kind: pref,
            provider_label: provider_label.clone(),
            adapter_luid,
            matched_adapter,
            loaded_modules,
        };
        let sess = WinMlSession {
            session,
            input_name,
            output_names,
            provider_label,
        };
        Ok((Box::new(sess), meta))
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::Path;

    use super::{LoadedModuleInfo, WinMlDevicePref, WinMlProbeReport, WinMlSessionMeta};
    use crate::{AiError, backend::Session};

    pub fn probe() -> Result<WinMlProbeReport, AiError> {
        Err(AiError::ProviderUnavailable(
            "WinML (Windows.AI.MachineLearning) is Windows-only".into(),
        ))
    }

    pub fn load_winml(
        _model_path: &Path,
        _pref: WinMlDevicePref,
    ) -> Result<(Box<dyn Session>, WinMlSessionMeta), AiError> {
        Err(AiError::ProviderUnavailable(
            "WinML (Windows.AI.MachineLearning) is Windows-only".into(),
        ))
    }

    pub fn inspect_loaded_modules() -> Vec<LoadedModuleInfo> {
        Vec::new()
    }
}

pub use platform::{inspect_loaded_modules, load_winml, probe};

/// Builds a summary line for `env.winml` from `SystemInfo` and loaded DLL metadata.
pub fn env_winml_label(sys: &SystemInfo, pref: WinMlDevicePref) -> String {
    format!(
        "Windows.AI.MachineLearning (inbox WinRT, {}, OS {})",
        pref.label(),
        sys.os_build
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(windows))]
    use crate::AiError;

    // TC-INT-SPKAI-005: WinML device preference parsing covers GPU/iGPU/CPU modes
    #[test]
    fn winml_device_pref_parses_known_modes() {
        assert_eq!(
            WinMlDevicePref::parse("dgpu"),
            Some(WinMlDevicePref::DirectXHighPerformance)
        );
        assert_eq!(
            WinMlDevicePref::parse("high-perf"),
            Some(WinMlDevicePref::DirectXHighPerformance)
        );
        assert_eq!(
            WinMlDevicePref::parse("igpu"),
            Some(WinMlDevicePref::DirectXMinPower)
        );
        assert_eq!(
            WinMlDevicePref::parse("min-power"),
            Some(WinMlDevicePref::DirectXMinPower)
        );
        assert_eq!(
            WinMlDevicePref::parse("directx"),
            Some(WinMlDevicePref::DirectX)
        );
        assert_eq!(
            WinMlDevicePref::parse("default"),
            Some(WinMlDevicePref::Default)
        );
        assert_eq!(WinMlDevicePref::parse("cpu"), Some(WinMlDevicePref::Cpu));
        assert_eq!(WinMlDevicePref::parse("invalid"), None);
        assert!(WinMlDevicePref::DirectXHighPerformance.is_gpu());
        assert!(!WinMlDevicePref::Cpu.is_gpu());
        assert!(!WinMlDevicePref::Default.is_gpu());
    }

    // TC-INT-SPKAI-005: LUID formatting matches DXGI adapter table and resolves GPU name
    #[test]
    fn winml_luid_matches_dxgi_adapter() {
        let luid = format_luid(0x0001_3d7f, 0);
        assert_eq!(luid, "0x0000000000013d7f");
        let adapters = vec![
            AdapterInfo {
                index: 0,
                name: "NVIDIA GeForce RTX 5070 Ti".into(),
                dedicated_vram_mb: 15995.0,
                luid: "0x0000000000013d7f".into(),
                driver_version: "32.0.16.2124".into(),
                is_software: false,
            },
            AdapterInfo {
                index: 1,
                name: "AMD Radeon(TM) Graphics".into(),
                dedicated_vram_mb: 485.8,
                luid: "0x0000000000017171".into(),
                driver_version: "32.0.21045.35002".into(),
                is_software: false,
            },
        ];
        let matched = match_adapter_by_luid(&adapters, &luid).unwrap();
        assert_eq!(matched.name, "NVIDIA GeForce RTX 5070 Ti");
        assert_eq!(matched.index, 0);
    }

    // TC-INT-SPKAI-005: WinML probe succeeds on Windows (WinRT inbox activation + DXGI match)
    // and fails cleanly with ProviderUnavailable on non-Windows without panicking.
    #[test]
    fn winml_probe_reports_platform_status_without_panic() {
        let res = probe();
        #[cfg(windows)]
        {
            let report = res.expect("WinML inbox WinRT probe must succeed on Windows 11");
            assert_eq!(report.os, "windows");
            assert!(!report.call_path.is_empty());
            assert_eq!(report.devices.len(), 5);
            assert!(
                report.devices.iter().any(|d| d.created),
                "at least one LearningModelDeviceKind must succeed on Windows"
            );
            assert!(
                report
                    .loaded_modules
                    .iter()
                    .any(|m| m.name == "Windows.AI.MachineLearning.dll" && m.loaded),
                "Windows.AI.MachineLearning.dll must be loaded after WinML probe"
            );
        }
        #[cfg(not(windows))]
        {
            assert!(matches!(res, Err(AiError::ProviderUnavailable(_))));
        }
    }
}
