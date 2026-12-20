# literaw-testkit

Test helpers: golden compare (delta-E, SSIM), fixtures loader, WARP adapter.

- Status: golden harness (SPEC-P02 T-P02-12) lives in `golden`; `demosaic_metrics`, `mosaic_synth` are earlier helpers. No WARP adapter yet.
- Dependencies: literaw-color, thiserror. Dev: literaw-core (self-test with node mock), tokio-util.
- Unsafe code: forbidden (`#![forbid(unsafe_code)]`).
- See docs/07-engineering/01_REPO_STRUCTURE.md.

## Golden harness (`golden`)

For golden tests of nodes P03–P10 rendered by the CPU reference executor (`literaw_core::graph::CpuExecutor` + node mock or real `NodeExec`):

- `fingerprint(&[f32]) -> u64`: FNV-1a 64 over LE bit patterns. Bit-exact determinism check (REQ-P02-18).
- `check_fingerprint(&[f32], expected: u64)`: `Err(GoldenError::Fingerprint)` on any bit difference.
- `check_delta_e(&[[f32; 3]], &[[f32; 3]], tolerance) -> Result<f64, GoldenError>`: max ΔE2000 over Lab pixels; `Err` if above `tolerance` or lengths differ.

Store the fingerprint of a reference render; compare bit-exact first, and fall back to ΔE only for goldens that are allowed to drift across platforms. Never regenerate a golden to make a test pass.
