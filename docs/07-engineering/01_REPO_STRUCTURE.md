# 01 — Repo Structure (Monorepo)

- **Mục đích:** Quy định cấu trúc repository, workspace Cargo, pnpm, quy ước đặt tên và ranh giới phụ thuộc giữa crate.
- **Phạm vi:** Toàn bộ mã nguồn LiteRAW Studio.
- **Chủ sở hữu:** Tech Lead
- **Trạng thái:** Draft
- **Liên kết:** [01_ARCHITECTURE_OVERVIEW](../04-architecture/01_ARCHITECTURE_OVERVIEW.md), [03_CODING_STANDARDS](03_CODING_STANDARDS.md)

## 1. Layout
```
literaw/
├─ Cargo.toml                 # [workspace] resolver="2", members, [workspace.dependencies], [workspace.lints]
├─ Cargo.lock
├─ rust-toolchain.toml        # channel = "1.85" (pin), components = rustfmt, clippy; targets = x86_64-pc-windows-msvc
├─ rustfmt.toml  clippy.toml  deny.toml  .cargo/config.toml
├─ package.json  pnpm-workspace.yaml  pnpm-lock.yaml  .nvmrc (Node 22 LTS)
├─ crates/
│  ├─ literaw-core/           # ParamStore, History, PipelineGraph, NodeCache, RenderScheduler, errors (không phụ thuộc GPU/AI trực tiếp: dùng trait)
│  ├─ literaw-raw-sys/        # FFI bindgen + build LibRaw (C++)  [unsafe]
│  ├─ literaw-raw/            # API an toàn trên raw-sys; trait RawDecoder; (feature "rawler")
│  ├─ literaw-gpu/            # wgpu context, buffer/texture pool, pass builder, WGSL shaders (crates/literaw-gpu/shaders/*.wgsl)
│  ├─ literaw-color/          # ma trận, ICC, DCP parser, LUT, ΔE, gamut mapping, film sim
│  ├─ literaw-ai/             # ort wrapper, ModelRegistry, Downloader, VramBudgeter, tasks (face, seg, inpaint, denoise)
│  ├─ literaw-retouch/        # smoothing, D&B, freq-sep, blemish, heal, liquify (MLS/TPS), guardrail metrics
│  ├─ literaw-preset/         # preset schema, xmp importer/exporter, amount scaling, pack
│  ├─ literaw-io/             # sidecar, migrations, SQLite cache, codecs (jpeg/tiff/png/webp/heif), EXIF, settings
│  ├─ literaw-license/        # ed25519 verify, license model (nhỏ, audit riêng)
│  ├─ literaw-testkit/        # helper test: golden compare (ΔE/SSIM), fixtures loader, WARP adapter
│  └─ literaw-app/            # Tauri host: commands, events, SessionManager, JobScheduler, net, updater glue
│     ├─ src/  build.rs  tauri.conf.json  capabilities/  icons/  nsis/ (installer.nsi hooks, languages)
├─ ui/                        # Svelte 5 + TS + Vite
│  ├─ src/
│  │  ├─ lib/{ipc,stores,i18n,tooltip,guide,components,panels,canvas,theme}/
│  │  ├─ routes/ (library, develop, batch, export, settings, guide)
│  │  └─ app.html main.ts
│  ├─ tests/ (vitest) e2e/ (playwright / tauri-driver)
│  └─ package.json vite.config.ts svelte.config.js eslint.config.js .prettierrc
├─ locales/                   # vi.json en.json _meta.json  (nguồn sự thật i18n)
├─ guide/                     # sổ hướng dẫn: vi/*.md en/*.md index.json + hình
├─ presets/                   # preset hệ thống (json + luts/*.cube + thumbs)
├─ profiles/                  # camera profiles (vn_neutral…), dcp-json
├─ models/                    # models.json (registry), gates/*.yaml, LICENSES/*.md, scripts/export_onnx.py  (KHÔNG commit *.onnx)
├─ testdata/                  # git-lfs: raw/ jpeg/ golden/ sidecars/ xmp/ lut/ faces/
├─ tools/
│  ├─ i18n-check/ (Rust/TS)   ├─ profile-gen/   ├─ model-qa/ (python)
│  ├─ bench/ (script đo RAM/FPS)  ├─ gen-schema/ (Rust schemars -> params.schema.json/.d.ts/tooltips)
│  └─ release/ (changelog, manifest)
├─ infra/                     # Terraform (R2, Worker, DNS) — xem 09-devops
├─ docs/                      # tài liệu dự án (bộ doc này)
├─ third_party/               # libraw (git submodule, pin tag), lensfun db, licenses
├─ .github/
│  ├─ workflows/{pr.yml, spec-gate.yml, nightly.yml, release.yml, codeql.yml, model-qa.yml}  (tên theo Q2 SPEC-F00)
│  ├─ ISSUE_TEMPLATE/ PULL_REQUEST_TEMPLATE.md CODEOWNERS dependabot.yml
├─ .gitattributes  (LFS: testdata/**, *.onnx không dùng)   .editorconfig  .gitignore
├─ CONTRIBUTING.md  CHANGELOG.md  LICENSE  THIRD_PARTY_NOTICES.md
```

## 2. Đồ thị phụ thuộc crate (cấm vòng, chỉ mũi tên xuống)
```mermaid
flowchart TD
  app[literaw-app] --> core[literaw-core]
  app --> io[literaw-io]
  app --> preset[literaw-preset]
  app --> lic[literaw-license]
  core --> color[literaw-color]
  core --> gpu[literaw-gpu]
  core --> raw[literaw-raw]
  core --> ai[literaw-ai]
  core --> retouch[literaw-retouch]
  retouch --> ai
  retouch --> gpu
  retouch --> color
  gpu --> color
  raw --> rawsys[literaw-raw-sys]
  preset --> io
  preset --> core
  io --> color
```
- `literaw-core` định nghĩa **trait** `GpuBackend`, `InferenceBackend`, `RawDecoder` để test với mock (không cần GPU thật); implement ở crate tương ứng, lắp ráp ở `literaw-app`.
- Tên package: `literaw-*`; module: snake_case. Crate `-sys` chỉ chứa FFI thô.
- `unsafe` cho phép ở: `literaw-raw-sys`, `literaw-raw`, `literaw-ai` (ort), `literaw-gpu` (nếu cần raw handle), còn lại `#![forbid(unsafe_code)]`.

## 3. Cargo workspace
```toml
[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.package]
edition = "2021"
rust-version = "1.85"
license = "LicenseRef-Proprietary"
version = "0.1.0"

[workspace.dependencies]
tauri = { version = "2", features = ["protocol-asset"] }
wgpu = "31"
ort = { version = "2", default-features = false, features = ["directml", "load-dynamic"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
schemars = "1"
memmap2 = "0.9"
trash = "5"
notify = "8"
ryu = "1"
tracing-subscriber = "0.3"
thiserror = "2"
anyhow = "1"
rayon = "1"
tokio = { version = "1", features = ["rt-multi-thread", "sync", "time", "fs"] }
tokio-util = "0.7"
blake3 = "1"
rusqlite = { version = "0.44", features = ["bundled"] }
ed25519-dalek = "3"
image = { version = "0.25", default-features = false }
tracing = "0.1"
# dev
insta = { version = "1", features = ["json"] }
proptest = "1"
criterion = "0.8"

[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"
[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "warn"
dbg_macro = "deny"
todo = "warn"

[profile.release]
lto = "thin"
codegen-units = 1
panic = "unwind"
strip = "symbols"
[profile.dev.package."*"]
opt-level = 2           # nhanh hơn khi chạy GPU/ảnh trong dev
```
(Số phiên bản theo BOM `13-open-source/01_OSS_CATALOG.md` §16; chốt ở IMP-FND-001, khóa bằng `Cargo.lock` — DEC-005.)

## 4. pnpm
```yaml
# pnpm-workspace.yaml
packages: ["ui", "tools/i18n-check", "tools/gen-schema"]
```
Scripts gốc (`package.json`): `dev` (tauri dev), `build`, `lint`, `test`, `i18n:check`, `schema:gen`, `e2e`. Node 22 LTS, pnpm 9 (corepack). `.npmrc`: `engine-strict=true`, `strict-peer-dependencies=true`.

## 5. Quy ước
- **Một nguồn schema tham số:** struct Rust + `schemars` trong `literaw-core` là nguồn sự thật (Q-P05-13); `tools/gen-schema` sinh `crates/literaw-core/params.schema.json`, TS `.d.ts`, danh mục slider (min/max/default/step), khóa tooltip. Cấm sửa file sinh tay (header "@generated").
- **Assets lớn**: `testdata/` qua Git LFS (giới hạn ~5 GB; RAW mẫu ≤ 40 file, có giấy phép chia sẻ). Model không vào git; `models/scripts/fetch.sh` tải theo registry.
- **Mã mẫu/third_party:** `third_party/libraw` submodule tag cố định; vá cục bộ (nếu có) ở `third_party/patches/*.patch`.
- **Feature flags Cargo:** `native-surface` (thử nghiệm), `rawler`, `cpu-fallback`, `profiling` (tracy), `devtools`.
- **CODEOWNERS:** `crates/literaw-gpu/**` @gpu-lead, `crates/literaw-ai/**` @ai-lead, `ui/**` @fe-lead, `locales/**` @pm-content, …
- **Biến môi trường:** `.env.example` (không bí mật), secrets chỉ ở GitHub Actions.


> **DEC-005:** Phiên bản crate trong tài liệu này chỉ minh hoạ; BOM (`13-open-source/01_OSS_CATALOG.md` §16) và lockfile là nguồn sự thật.
