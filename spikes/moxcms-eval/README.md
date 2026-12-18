# Spike `moxcms-eval` (SPEC-P04 T-P04-08)

Timeboxed spike evaluating `moxcms` (`0.9.3`) against `lcms2` (`6.3.0`) for **Q-P04-05**, **REQ-P04-13**, and **REQ-P04-21**.
This crate is standalone (`[workspace]` isolated from the root workspace) and does not modify product crates or the root `Cargo.toml`/`Cargo.lock` (Constitution 13.1).

## Running

```bash
source ~/.cargo/env
cargo test --manifest-path spikes/moxcms-eval/Cargo.toml
cargo run --release --manifest-path spikes/moxcms-eval/Cargo.toml
cargo deny --offline --config deny.toml --manifest-path spikes/moxcms-eval/Cargo.toml check licenses bans sources
```

## License check (BOM / Constitution 8.1)

- `moxcms` `0.9.3`: `BSD-3-Clause OR Apache-2.0` (allowed by `deny.toml`; referenced in `docs/13-open-source/01_OSS_CATALOG.md` §3 & §16 #3, not yet added to product `Cargo.toml` / `Cargo.lock`).
- `moxcms` transitive dependencies: `pxfm@0.2.2` (`BSD-3-Clause OR Apache-2.0`), `num-traits@0.2.19` (`MIT OR Apache-2.0`).
- `lcms2` `6.3.0` + `lcms2-sys` `4.2.0`: `MIT` (dev/reference comparison only).
- `cargo deny check licenses bans sources`: **PASS** (`bans ok, licenses ok, sources ok`).

## Key findings (Q-P04-05)

1. **ICC encode (v2 vs v4):**
   - `moxcms 0.9.3` encodes valid **ICC v4.4** (or v4.3 with CICP) matrix/TRC profiles (~650 B) for all 4 export spaces (`LiteRAW sRGB`, `LiteRAW Display P3`, `LiteRAW AdobeRGB-compatible (1998)`, `LiteRAW Rec.2020 (gamma 2.4)`), verified by `lcms2::Profile::new_icc` (`is_matrix_shaper == true`), with colorant error `≤ 7.6e-6` vs `literaw-color` f64 Bradford D50 matrices (requirement: `≤ 1e-4`).
   - **Limitation:** `moxcms 0.9.3` **cannot emit ICC v2** (`version_internal` is private; `writer.rs` promotes any `< V4_0` profile to `V4_0`). It **does** decode ICC v2 profiles cleanly (verified on `lcms2` v2.4 sRGB: mean ΔE00 `0.0032`, max `0.0541`).
2. **LUT-based monitor profiles (`mAB ` / `mBA `):**
   - `moxcms 0.9.3` parses and evaluates v4 `mAB ` (`A2B1`) and `mBA ` (`B2A1`) multidimensional CLUT profiles cleanly in both directions (`Rec2020-lin -> LUT monitor` and `LUT monitor -> Rec2020-lin`).
3. **f32 accuracy vs `lcms2` (17³ grid = 4,913 pts, RelativeColorimetric, no BPC):**
   - Matrix/TRC (sRGB v4, sRGB v2.4, Display P3, AdobeRGB-compat, Rec.2020 γ2.4): mean ΔE00 `0.0026–0.0032`, p95 `≤ 0.0080`, max `≤ 0.0569`.
   - Synthetic 17³ `mAB`/`mBA` LUT monitor: mean ΔE00 `0.0022–0.0025`, p95 `≤ 0.0065`, max `≤ 0.0579` (when using `features = ["options"]`, `prefer_fixed_point: false`, `InterpolationMethod::Tetrahedral`, `BarycentricWeightScale::High`, compared against `lcms2` `NO_CACHE | NO_OPTIMIZE`).
   - All 10 transforms pass REQ-P04-13 / AC-P04-06 (`mean ≤ 0.1`, `max ≤ 0.5`) with ~10×–30× margin.
4. **3D LUT bake CPU timing (`moxcms` f32, release):**
   - 33³: `0.84 ms` (sRGB) / `1.89 ms` (LUT mBA) — budget `≤ 30 ms`.
   - 65³: `3.10 ms` (sRGB) / `4.15 ms` (LUT mBA) — budget `≤ 150 ms`.

## Recommendation for Q-P04-05 & T-P04-09

- **Go with `moxcms` `0.9.3`** (default ship path in Q-P04-05) with `features = ["options"]`, `prefer_fixed_point: false`, `InterpolationMethod::Tetrahedral`, `BarycentricWeightScale::High`.
- Export ICC v4.4 via `moxcms::ColorProfile::encode()` (no `tools/icc-gen` needed unless strict legacy ICC v2 export is required later).
- Note on out-of-gamut f32 inputs: `moxcms` clamps `[0, 1]` by default (whereas `lcms2` `RGB_FLT` is unbounded); N18 already gamut-maps into `[0, 1]` before LUT evaluation.
