# `mini-workspace` Fixture (T-D07-01)

Minimal, deterministic fixture capturing the real input shapes of LiteRAW Studio's Cargo (`x86_64-pc-windows-msvc`), pnpm workspace (`lockfileVersion: '9.0'`), Vite bundle trace, `THIRD_PARTY.toml`, and `models.lock.json` (v2).

## Verified Tooling & Input Versions (2026-12-30)

- **Rust / Cargo:** `cargo 1.97.0 (c980f4866 2026-06-30)`, `rustc 1.97.0 (2d8144b78 2026-07-07)`, target `x86_64-pc-windows-msvc`
- **Node / pnpm:** `node v22.22.1`, `pnpm 9.15.0`, `pnpm-lock.yaml` `lockfileVersion: '9.0'`
- **Vite / Svelte:** `vite 8.4.4`, `svelte 5.62.0`
- **CI-only tools verified (excluded from shipped bundle):**
  - Rust: `cargo-about` (not bundled; CI-only license evidence collector), `cargo-deny` (CI-only policy gate), `proptest` / `cc` (`dev`/`build` deps → `scope: excluded` in SBOM)
  - npm: `vitest 5.1.2`, `eslint 10.17.0`, `typescript 6.0.3`, `vite 8.4.4`, `@sveltejs/vite-plugin-svelte 7.4.0`, `@inlang/paraglide-js 3.5.1`, `axe-core 4.14.1`, `jsdom 31.3.0`, `@playwright/test 1.66.1` (not in Vite bundle → `scope: excluded` in SBOM)
- **Runtime-in-`devDependencies` finding:**
  - `svelte@5.62.0` is declared under `ui/package.json#devDependencies`, yet Vite 8.4.4 bundles **108 runtime modules** (`svelte/src/attachments/index.js`, `svelte/src/constants.js`, `svelte/src/events/index.js`, `svelte/src/internal/client/...`) into `ui/dist/`. Therefore, `tools/notices` MUST classify npm packages as shipped whenever they appear in the Vite bundle trace, regardless of `dependencies` vs `devDependencies`.

## Test Case Mapping

- **`// TC-UNIT-SBOM-001` (AC-D07-01):** Root `mini-workspace/` files:
  - Cargo (`cargo-metadata-windows.json` + `cargo-about.json`): 2 shipped crates (`serde@1.0.230` depended on by both `mini-app` and `mini-core` to exercise purl deduplication; `windows-sys@0.59.0` gated by `cfg(windows)`), plus 1 build-only crate (`cc@1.2.15`) and 1 dev-only crate (`proptest@1.12.0`) → `scope: excluded`.
  - npm (`pnpm-lock.yaml` + `vite-bundle-trace.json` + `installed_packages/`): 2 shipped packages (`@floating-ui/dom@1.8.1` in `dependencies` and `svelte@5.62.0` in `devDependencies` but present in `vite-bundle-trace.json`), plus 1 dev-only package (`vitest@5.1.2`, absent from `vite-bundle-trace.json`) → `scope: excluded`. (`installed_packages/` mirrors installed `node_modules/` metadata without hitting `.gitignore`.)
  - Native/data (`THIRD_PARTY.toml`): 1 DLL (`LibRaw@0.22.3`, `LGPL-2.1-only`, `linking = "dynamic"`, `hash_source = "signed-stage"`) + 1 font (`Be Vietnam Pro@1.0.0`, `OFL-1.1`).
  - Model (`models.lock.json`): 1 shipped model (`mediapipe-face-detector-short@1.0.0`, `ship: true`).
  - Total shipped components: **7** (2 crates + 2 npm + 1 DLL + 1 font + 1 model).
- **`// TC-UNIT-SBOM-008` (AC-D07-12):** `variants/npm-violations/` files:
  - `@floating-ui/dom@1.8.1` (production, `MIT`) — allowed.
  - `acme-unlicensed@1.0.0` (production, `UNLICENSED`, in Vite bundle) — violation #1.
  - `gpl-runtime-helper@0.1.0` (`devDependencies`, `GPL-3.0-only`, present in `vite-bundle-trace.json`) — violation #2.
  - `vitest@5.1.2` (`devDependencies`, `MIT`, absent from `vite-bundle-trace.json`) — excluded CI/dev tool.


## Running the checks

Run `cargo test -p notices` for the source and policy tests, or inspect the
normalized fixture with
`cargo run -p notices -- check --fixture tools/notices/tests/fixtures/mini-workspace --list`.
The model and native license files in this fixture are synthetic test evidence.

For the repository check, the Vite build writes its trace to
`node_modules/.cache/literaw/vite-bundle-trace.json`. From the repository root,
provide the release graph's `cargo about generate --format json` output at
`target/notices/cargo-about.json` or via `--cargo-about`. The check reads
`third_party/THIRD_PARTY.toml` and license texts organized as
`third_party/licenses/<SPDX id>.txt`, and uses the repository model lock
unless given `--model-lock`.
