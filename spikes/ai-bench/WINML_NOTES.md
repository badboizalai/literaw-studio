# O2 WinML probe — notes (SPEC-F03 T-F03-05)  — STATUS: NOT RUN (no Windows in the spike session)

Everything below is desk research from package metadata that was reachable (`api.nuget.org`); `learn.microsoft.com`
and `ai.google.dev` were blocked in the session. Nothing here was executed. Mark as **không kết luận (not concluded)**.

## Evidence gathered (NuGet `.nuspec`, 2026-12-16)
| Package | Latest seen | Facts from its nuspec |
|---|---|---|
| `Microsoft.Windows.AI.MachineLearning` (Windows ML runtime) | 2.6.93 stable (2.9.42-experimental) | "provides the Windows ML runtime, ONNX Runtime integration, and DirectML support"; 2.6.93 "Includes ONNX Runtime 1.30.1"; **"Minimum OS: Windows 10 19H1 (Build 18362) or later. For support down to 17763 install Microsoft.WindowsAppSDK.ML"**; `requireLicenseAcceptance=true` (EULA `license.txt`, not read) |
| `Microsoft.WindowsAppSDK.ML` | 2.7.2 | depends on `Microsoft.WindowsAppSDK.Base/Foundation` 2.7.2 + `Microsoft.Windows.AI.MachineLearning [2.5.103,3.0)`; groups: native + net6/net8 (no Rust projection) |
| `Microsoft.ML.OnnxRuntime.DirectML` | **1.24.4 (last)** | ORT with DML EP. No 1.25+ DML build exists on NuGet while `Microsoft.ML.OnnxRuntime` is at 1.32.0 → corroborates "DirectML in maintenance" (RISK-005) |
| `Microsoft.AI.DirectML` | 1.15.4 | redistributable `DirectML.dll`; EULA allows distributing it "in applications ... that run on Windows and Xbox" (section 1a, full text in nupkg `LICENSE.txt`) — Legal to confirm (Q4) |

## Open questions the probe must answer (AC-F03-07)
1. Callable from Rust? Candidate paths: (a) WinRT projection through the `windows` crate (`Microsoft.Windows.AI.MachineLearning`
   is a WinRT component — needs Windows App SDK bootstrap/dynamic-dependency or self-contained deployment from unpackaged Win32/Tauri);
   (b) skip WinML APIs and only use its ORT build + EP catalogue via the ORT C API (`ort` crate `load-dynamic` against the
   `onnxruntime.dll` the WinML package ships — then the Rust API is identical to O1/O3).
2. Runs on Windows 10 22H2 (build 19045 >= 18362)? nuspec says yes at package level; runtime EP discovery/download behaviour on Win10 unverified.
3. Which EP is actually chosen (DML vs vendor EPs) and can the app pin it (determinism, DEC-033)?
4. Redistribution/EULA and installer impact (framework-dependent Windows App SDK runtime vs self-contained; NFR-021).

## Plan (≤ 0.5 day, on M-B Win10 22H2 and a Win11 box)
- Minimal C#/PowerShell or Rust `windows` crate sample creating a WinML session for `selfie_multiclass_256x256.fp32.onnx`, print selected EP + latency (50 runs).
- Check path (b) first: load WinML's `onnxruntime.dll` via `ORT_DYLIB_PATH` into `spike-ai-bench --backend ort-cpu/ort-dml` and compare `ort::info()`.
- Record Windows build, App SDK version, exact EP list; result goes to `verification.md` section 2.3 (backend O2) and ADR-012 decision matrix.
