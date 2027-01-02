# Chỉ mục spec — LiteRAW Studio 1.0

| Mục | Nội dung |
|---|---|
| Mục đích | Danh mục **55 spec** của bản 1.0 (theo `docs/14-spec-driven/04_SPEC_MAP.md`) kèm trạng thái và liên kết thư mục spec |
| Phạm vi | `specs/features/SPEC-*/` (spec.md, plan.md, contracts/, tasks.md, verification.md); change proposal ở `specs/changes/` |
| Chủ sở hữu | Tech Lead (A) · PM (theo dõi) · Opus spec-writer (soạn nháp) |
| Trạng thái | Draft — cập nhật mỗi khi một spec đổi trạng thái (sau SPEC-F00, bảng này nên được `speclint` sinh tự động) |
| Liên quan | [Hiến chương](constitution.md) · [Templates](_templates/) · [SDD methodology](../docs/14-spec-driven/01_SDD_METHODOLOGY.md) · [Spec map](../docs/14-spec-driven/04_SPEC_MAP.md) · [Master plan](../docs/14-spec-driven/05_IMPLEMENTATION_MASTER_PLAN.md) · [PROJECT_BRIEF](../docs/PROJECT_BRIEF.md) |

**Vòng đời:** `Draft → Review → Approved → Implementing → Verified → Done` (+ `Superseded`). "Chưa viết" = chưa có thư mục spec. Spec từ Approved trở đi chỉ đổi qua `specs/changes/CHG-nnnn-*` (Constitution Điều 13; SDD §4–5).
**Agent:** O = Opus (spec/plan/review), S = Sonnet (implement), H = Haiku (test boilerplate/i18n) — theo spec map; routing chi tiết từng task nằm trong `tasks.md`.


## Nhóm F — Foundation (Sprint 0–1)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-F00 | Monorepo, toolchain, CI skeleton, constitution checks | — | S0 | O/S | CI xanh, spec-lint, cargo-deny | Approved | [SPEC-F00-monorepo-ci](features/SPEC-F00-monorepo-ci/spec.md) |
| SPEC-F01 | Spike & ADR: LibRaw build MSVC (Actions) + WSL dev | F00 | S0 | S | Build artefact chạy decode 5 file | Approved | [SPEC-F01-spike-libraw-build](features/SPEC-F01-spike-libraw-build/spec.md) |
| SPEC-F02 | Spike & ADR: Preview sink (WebView2 SharedBuffer vs custom protocol vs native surface) | F00 | S0 | S | Benchmark latency p95 | Approved | [SPEC-F02-spike-preview-sink](features/SPEC-F02-spike-preview-sink/spec.md) |
| SPEC-F03 | Spike & ADR: ONNX Runtime DirectML via `ort` + CPU fallback | F00 | S0 | S | Chạy 1 model trên 3 GPU | Approved | [SPEC-F03-spike-ai-runtime](features/SPEC-F03-spike-ai-runtime/spec.md) |
| SPEC-F04 | Typed IPC contracts (tauri-specta), error model, events | F00 | S1 | S | Contract test TS↔Rust | Approved | [SPEC-F04-typed-ipc](features/SPEC-F04-typed-ipc/spec.md) |
| SPEC-F05 | i18n framework vi/en runtime + key lint + tooltip component skeleton | F00 | S1 | S/H | Key-parity test, lint no-hardcoded-string | Approved | [SPEC-F05-i18n-tooltip-foundation](features/SPEC-F05-i18n-tooltip-foundation/spec.md) |
| SPEC-F06 | Logging, tracing, crash handler, diagnostics bundle | F00 | S1 | S | Unit + manual crash test | Approved | [SPEC-F06-logging-crash-diagnostics](features/SPEC-F06-logging-crash-diagnostics/spec.md) |

## Nhóm P — Pipeline lõi (Sprint 1–3)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-P01 | RAW decode + metadata + embedded preview (7 hãng) | F01 | S1 | S | Integration test mỗi hãng; fuzz parser | Approved | [SPEC-P01-raw-decode-metadata](features/SPEC-P01-raw-decode-metadata/spec.md) |
| SPEC-P02 | Processing graph, parameter model, node cache, invalidation | F04 | S1–S2 | O/S | Property test (cache đúng), bench | Approved | [SPEC-P02-processing-graph-params](features/SPEC-P02-processing-graph-params/spec.md) |
| SPEC-P03 | Demosaic GPU (RCD/HQ-Menon Bayer, Markesteijn X-Trans) | P01,P02 | S2 | S | Golden (ΔE vs reference), bench | Approved | [SPEC-P03-demosaic-gpu](features/SPEC-P03-demosaic-gpu/spec.md) |
| SPEC-P04 | Color pipeline: camera matrix/DCP, working space Rec.2020 linear, output ICC (lcms2) | P03 | S2 | O/S | ColorChecker ΔE00, CPU≈GPU | Approved | [SPEC-P04-color-pipeline](features/SPEC-P04-color-pipeline/spec.md) |
| SPEC-P05 | WB + Exposure + Tone (HL/Sh/W/B local tone) + Presence (Texture/Clarity/Dehaze/Vib/Sat) | P04 | S2 | S | Golden + property (monotonic) | Approved | [SPEC-P05-wb-exposure-tone-presence](features/SPEC-P05-wb-exposure-tone-presence/spec.md) |
| SPEC-P06 | Tone curve (parametric + point, RGB/R/G/B) | P05 | S3 | S/H | Property (monotonic, endpoints) | Approved | [SPEC-P06-tone-curve](features/SPEC-P06-tone-curve/spec.md) |
| SPEC-P07 | HSL/Color mixer 8 band + Color grading 3-way | P05 | S3 | S | Golden + property (band weights sum) | Approved | [SPEC-P07-hsl-color-grading](features/SPEC-P07-hsl-color-grading/spec.md) |
| SPEC-P08 | Profile & LUT (.cube 3D/1D, Hald) | P04 | S3 | S | Round-trip test, golden | Approved | [SPEC-P08-profile-lut](features/SPEC-P08-profile-lut/spec.md) |
| SPEC-P09 | Detail: sharpening + NR cổ điển | P05 | S3 | S | Golden, bench | Approved | [SPEC-P09-detail-sharpen-denoise](features/SPEC-P09-detail-sharpen-denoise/spec.md) |
| SPEC-P10 | Optics: lensfun distortion/vignette/CA + Geometry crop/rotate | P04 | S3 | S | Golden grid chart | Approved | [SPEC-P10-optics-geometry](features/SPEC-P10-optics-geometry/spec.md) |
| SPEC-P11 | Preview pyramid, tile export, memory budget | P02,F02 | S3 | O/S | Bench RAM/latency (NFR) | Approved | [SPEC-P11-preview-pyramid-memory](features/SPEC-P11-preview-pyramid-memory/spec.md) |
| SPEC-P12 | Export encoders (JPEG/TIFF/PNG, HEIF/AVIF Should) + metadata + ICC embed | P11 | S3 | S | Integration, ΔE preview≈export | Approved | [SPEC-P12-export-encoders](features/SPEC-P12-export-encoders/spec.md) |
| SPEC-P13 | Sidecar `.literaw.json` (schema, version, migration, autosave) + History/Snapshot | F04 | S2–S3 | S/H | JSON Schema validate, migration tests | Approved | [SPEC-P13-sidecar-history](features/SPEC-P13-sidecar-history/spec.md) |
| SPEC-P14 | Non-RAW codecs (FR-002, IMP-RAW-005/006, TC-INT-RAW-018) | P01 | S3 | S | Round-trip, fuzz decode, ICC giữ nguyên | Chưa viết | — |

## Nhóm M — Mask, AI & Heal (Sprint 4–5)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-M01 | Mask engine: brush, linear, radial, range (luma/color), combine ops, feather | P02 | S4 | S | Property + golden | Draft | [SPEC-M01-mask-engine](features/SPEC-M01-mask-engine/spec.md) |
| SPEC-M02 | AI runtime: model registry, download CDN + sha256, VRAM budget, license gate | F03 | S4 | O/S | Contract + license-gate CI | Draft | [SPEC-M02-ai-runtime-model-registry](features/SPEC-M02-ai-runtime-model-registry/spec.md) |
| SPEC-M03 | Face detection + landmarks (MediaPipe) | M02 | S4 | S | Accuracy on test set (IoU/NME) | Draft | [SPEC-M03-face-detection-landmarks](features/SPEC-M03-face-detection-landmarks/spec.md) |
| SPEC-M04 | Face/skin parsing (model thương mại hợp lệ — giải BLK-008) | M02,M03 | S4 | O/S | mIoU per class, tông da bias test | Draft | [SPEC-M04-face-skin-parsing](features/SPEC-M04-face-skin-parsing/spec.md) |
| SPEC-M05 | Subject / sky / person segmentation masks | M02 | S4 | S | mIoU, latency | Draft | [SPEC-M05-subject-sky-person-seg](features/SPEC-M05-subject-sky-person-seg/spec.md) |
| SPEC-M06 | Heal / Clone (PatchMatch/Poisson) + Remove AI (LaMa) | M01,M02 | S5 | S | Golden + user review | Draft | [SPEC-M06-heal-clone-remove](features/SPEC-M06-heal-clone-remove/spec.md) |

## Nhóm R — Retouch (Sprint 5–6)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-R01 | Skin smoothing 4 mode: high-pass, frequency separation, neutral-gray D&B tự động, AI (sau) | M04 | S5 | O/S | **TRS metric**, golden, BAP | Draft | [SPEC-R01-skin-smoothing](features/SPEC-R01-skin-smoothing/spec.md) |
| SPEC-R02 | Blemish detect + auto heal; wrinkle/dark-circle reduction | M04,M06 | S5–S6 | S | Precision/recall blemish, BAP | Draft | [SPEC-R02-blemish-wrinkle-dark-circle](features/SPEC-R02-blemish-wrinkle-dark-circle/spec.md) |
| SPEC-R03 | Skin tone unify, cool-white/warm-white, redness removal | M04,P07 | S6 | S | Skin hue/C* targets, ΔE face-neck | Draft | [SPEC-R03-skin-tone-unify](features/SPEC-R03-skin-tone-unify/spec.md) |
| SPEC-R04 | Eyes (brighten, vessels), teeth whiten, lips | M04 | S6 | S | Golden, guardrail | Draft | [SPEC-R04-eyes-teeth-lips](features/SPEC-R04-eyes-teeth-lips/spec.md) |
| SPEC-R05 | Face-aware liquify (landmark mesh warp, MLS) | M03 | S6 | O/S | Displacement %, line-bend metric | Draft | [SPEC-R05-face-liquify](features/SPEC-R05-face-liquify/spec.md) |
| SPEC-R06 | Beauty guardrails engine G-01..G-11 + Context Profile defaults | R01–R05 | S6 | S | Unit per rule, E2E warning | Draft | [SPEC-R06-beauty-guardrails](features/SPEC-R06-beauty-guardrails/spec.md) |
| SPEC-R07 | Body reshape (Could) | M05 | v1.1 | S | — | Draft | [SPEC-R07-body-reshape](features/SPEC-R07-body-reshape/spec.md) |

## Nhóm L — Look, Preset, Effects (Sprint 7)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-L01 | Preset engine (JSON schema, Amount 0–200 nội suy, skin_protect) | P05–P08 | S7 | S | Property (Amount 0 = identity, 100 = preset) | Draft | [SPEC-L01-preset-engine](features/SPEC-L01-preset-engine/spec.md) |
| SPEC-L02 | Import Lightroom/ACR `.xmp` (crs:*) mapping | L01 | S7 | S | Mapping table tests, sample presets tự tạo | Draft | [SPEC-L02-xmp-import](features/SPEC-L02-xmp-import/spec.md) |
| SPEC-L03 | Effects: grain, vignette, glow/bloom, halation, light rays, light leak | P05 | S7 | S | Golden | Draft | [SPEC-L03-effects](features/SPEC-L03-effects/spec.md) |
| SPEC-L04 | Context Profiles UI + 15 profile + trend pack ≥ 30 preset (đã qua §4.4) | L01,R06 | S7 | O/S + TC | BAP rút gọn | Draft | [SPEC-L04-context-profiles-trend-pack](features/SPEC-L04-context-profiles-trend-pack/spec.md) |
| SPEC-L05 | Lens blur theo depth (Should) | M05 | v1.1 | S | Golden | Draft | [SPEC-L05-lens-blur-depth](features/SPEC-L05-lens-blur-depth/spec.md) |

## Nhóm U — App & UX (Sprint 2–9, song song)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-U01 | App shell, layout, panels, modes One-click/Cơ bản/Chuyên sâu | F04,F05 | S2 | S | Component tests, E2E | Draft | [SPEC-U01-app-shell-modes](features/SPEC-U01-app-shell-modes/spec.md) |
| SPEC-U02 | Library: folder browse, thumbnails cache (SQLite), rating/flag, compare | P01 | S2–S3 | S | E2E, bench 1000 ảnh | Approved | [SPEC-U02-library-thumbnails](features/SPEC-U02-library-thumbnails/spec.md) |
| SPEC-U03 | Develop panels + controls (slider reset, numeric, histogram, curve editor, color wheels) | P05–P10 | S3–S4 | S | Component + E2E | Approved | [SPEC-U03-develop-panels-controls](features/SPEC-U03-develop-panels-controls/spec.md) |
| SPEC-U04 | Before/after, zoom 100%, mask overlay | F02,M01 | S4 | S | E2E | Draft | [SPEC-U04-before-after-zoom-overlay](features/SPEC-U04-before-after-zoom-overlay/spec.md) |
| SPEC-U05 | Tooltip system 3 tầng + content catalog binding | F05 | S4–S8 | S/H | Test: mọi control có key; snapshot | Draft | [SPEC-U05-tooltip-3-levels-catalog](features/SPEC-U05-tooltip-3-levels-catalog/spec.md) |
| SPEC-U06 | In-app user guide viewer (markdown vi/en, search, deep link) | F05 | S8 | S | E2E deep-link | Approved | [SPEC-U06-user-guide-viewer](features/SPEC-U06-user-guide-viewer/spec.md) |
| SPEC-U07 | Onboarding (chọn ngôn ngữ, ngữ cảnh, GPU check, tour) | U01 | S8 | S | E2E | Approved | [SPEC-U07-onboarding](features/SPEC-U07-onboarding/spec.md) |
| SPEC-U08 | Batch: copy/paste/sync, group-by-person (v1.x), batch export queue | P12,M03 | S8 | S | E2E 200 ảnh, bench | Approved | [SPEC-U08-batch-sync-group-queue](features/SPEC-U08-batch-sync-group-queue/spec.md) |
| SPEC-U09 | Settings, GPU selection, cache mgmt, shortcuts | U01 | S8 | S/H | E2E | Draft | [SPEC-U09-settings-gpu-cache-shortcuts](features/SPEC-U09-settings-gpu-cache-shortcuts/spec.md) |

## Nhóm D — Distribution & Ops (Sprint 8–11)

| ID | Tên | Phụ thuộc | Sprint | Agent | Exec-spec | Trạng thái | Thư mục |
|---|---|---|---|---|---|---|---|
| SPEC-D01 | NSIS installer vi/en, file association, WebView2, portable zip | all | S8–S9 | S | Installer test matrix | Draft | [SPEC-D01-nsis-installer-portable](features/SPEC-D01-nsis-installer-portable/spec.md) |
| SPEC-D02 | Code signing (Azure Trusted Signing/EV) trong CI | D01 | S9 | S | Signature verify job | Approved | [SPEC-D02-code-signing](features/SPEC-D02-code-signing/spec.md) |
| SPEC-D03 | Auto-update (Tauri updater, minisign, channels, rollback) | D01 | S9 | S | Mock server integration | Draft | [SPEC-D03-auto-update](features/SPEC-D03-auto-update/spec.md) |
| SPEC-D04 | License offline ed25519 + trial + activation API (Worker) | D01 | S8–S9 | O/S | Crypto unit tests | Approved | [SPEC-D04-license-trial-activation](features/SPEC-D04-license-trial-activation/spec.md) |
| SPEC-D05 | Terraform infra (R2, CDN, Worker, Sentry) | D03,D04 | S8 | S | `terraform validate/plan` CI | Approved | [SPEC-D05-terraform-infra](features/SPEC-D05-terraform-infra/spec.md) |
| SPEC-D06 | Telemetry opt-in + privacy | F06 | S9 | S | Unit: no PII payload | Draft | [SPEC-D06-telemetry-privacy](features/SPEC-D06-telemetry-privacy/spec.md) |
| SPEC-D07 | Third-party notices + SBOM (CycloneDX) | all | S10 | H | SBOM job | Draft | [SPEC-D07-notices-sbom](features/SPEC-D07-notices-sbom/spec.md) |

## Tổng hợp
- Tổng theo bảng: **55 spec**. Approved: 26 · Draft: 28 · Chưa viết: 1.
- Spec chưa thuộc 1.0 (SPEC-R07, SPEC-L05) giữ Draft (spec map).
- Spike F01–F03: time-box 3 ngày, spike nằm trong `spikes/<name>/` trên `main` (crate `publish = false`, không phải dependency của app — CHG-014); đầu ra là ADR đề xuất: ADR-011 (đề xuất) LibRaw build route, ADR-012 (accepted 2026-12-19, CHG-0024) Preview sink, ADR-013 (đề xuất) AI inference backend (cập nhật ADR-006).

## Change proposals
Thư mục `changes/`. Trạng thái theo template `_templates/change-proposal.md` (SDD §5; Constitution Điều 13).

| ID | Spec đích | Nội dung | Quyết định | Trạng thái |
|---|---|---|---|---|
| [CHG-001](changes/CHG-001-p02-ai-mask-nodes.md) | SPEC-P02 | Thêm node A01–A04 (AI/mask AI), cache mask theo (hash ảnh, model@version) | DEC-033, DEC-034, DEC-035 | Merged |
| [CHG-002](changes/CHG-002-p13-face-index.md) | SPEC-P13 | `face_index` → `face_ref`, tham chiếu mask AI, sidecar schema v1 → v2 + migration | DEC-033, DEC-034 | Merged |
| [CHG-003](changes/CHG-003-p02-highlight-reconstruction-n04.md) | SPEC-P02 | Highlight reconstruction chuyển từ N07 sang cuối N04 | DEC-036 | Merged |
| [CHG-004](changes/CHG-004-p13-rating-0-5.md) | SPEC-P13 | Rating 0..5; "loại" chỉ qua flag | DEC-043 | Merged |
| [CHG-005](changes/CHG-005-p02-p03-denoise-after-demosaic-tca-n17.md) | SPEC-P02, P03 | Denoise sau demosaic (N04N), TCA vào N17, N10D chính thức | DEC-054, 055, 056 | Merged |
| [CHG-006](changes/CHG-006-p02-p13-heal-node-n04r.md) | SPEC-P02, P13 | Node N04R heal/clone/remove, section `heal.ops[]`, tham số retouch nguyên 0–100 | DEC-063, 074, 078 | Merged |
| [CHG-007](changes/CHG-007-p02-p08-amount-types-skin-protect-scope.md) | SPEC-P02, P08 | Kiểu Amount mới `lerp_mired`/`lerp_polar`/`discrete`, `look.skin_protect_scope` | DEC-058, 059, 092 | Merged |
| [CHG-008](changes/CHG-008-p12-p13-api-data-batch-queue.md) | SPEC-U08 → P12, P13, U01, U02, M02, F04 | `exp_start{paramsSnapshot}`, `meta.last_batch_id`, command/event batch-queue-face (05_API §10), `queue.json`/`faces.db` (06 §1, §6) | DEC-105…110 | Merged |
| [CHG-009](changes/CHG-009-u01-settings-v2-shortcut-overrides.md) | SPEC-U09 → U01, F05, M02, P11, U02, P04, F06 | `settings.json` schema v2 + migrate v1→v2, `ShortcutRegistry.applyOverrides`, command GPU/cache/paths (05_API §3) | DEC-111…114 | Merged |
| (không có tệp) CHG-0014 | SPEC-F01…F03 (spike) | Mã spike trên main trong `spikes/` (`ai-bench`, `moxcms-eval`, `preview-sink`); không có tệp CHG trong `changes/` | — | Merged (ghi nhận) |
| [CHG-0015](changes/CHG-0015-approve-SPEC-P06-tone-curve.md) | SPEC-P06 | Duyệt tone curve, đóng Q-P06-01…06 | DEC-165 | Approved |
| [CHG-0016](changes/CHG-0016-approve-SPEC-P07-hsl-color-grading.md) | SPEC-P07 | Duyệt HSL/color grading, đóng Q-P07-01…06 | DEC-166 | Approved |
| [CHG-0017](changes/CHG-0017-approve-SPEC-P08-profile-lut.md) | SPEC-P08 | Duyệt profile & LUT, đóng Q-P08-01…08 | DEC-167 | Approved |
| [CHG-0018](changes/CHG-0018-approve-SPEC-P09-detail-sharpen-denoise.md) | SPEC-P09 | Duyệt sharpen/NR, đóng Q-P09-03…07 | DEC-168 | Approved |
| [CHG-0019](changes/CHG-0019-approve-SPEC-P10-optics-geometry.md) | SPEC-P10 | Duyệt optics/geometry, đóng Q-P10-01…09 | DEC-169 | Approved |
| [CHG-0020](changes/CHG-0020-approve-SPEC-P11-preview-pyramid-memory.md) | SPEC-P11 | Duyệt preview pyramid/memory, đóng Q-P11-01…09 | DEC-170 | Approved |
| [CHG-0021](changes/CHG-0021-approve-SPEC-P12-export-encoders.md) | SPEC-P12 | Duyệt export encoders, đóng Q-P12-01…11 | DEC-171 | Approved |
| [CHG-0022](changes/CHG-0022-approve-SPEC-U03-develop-panels-controls.md) | SPEC-U03 | Duyệt develop panels, đóng Q-U03-01…09 | DEC-172 | Approved |
| [CHG-0023](changes/CHG-0023-f04-p02-followups.md) | SPEC-F04, SPEC-P02 | `DegradeReason` `lut_missing`/`ai_unavailable`, halo N10D, key `edit.curve.param_*` | DEC-173, DEC-174 | Approved |
| [CHG-0024](changes/CHG-0024-sync-approvals.md) | SPEC-F02, P06…P12, U03 | Đồng bộ README/DEC, chấp nhận ADR-012, BOM `webview2-com`/`windows` | DEC-175, DEC-176 | Approved |
| [CHG-0065](changes/CHG-0065-approve-u08-batch-queue/proposal.md) | SPEC-U08 | Duyệt SPEC-U08 v0.3 (đóng Q-U08-01…10, hoãn nhóm theo người v1.x) | DEC-177 | Approved |
| [CHG-0066](changes/CHG-0066-approve-u06-guide-viewer/proposal.md) | SPEC-U06 | Duyệt SPEC-U06 v0.2 (đóng Q-U06-01…07, đồng bộ build/F1/ngăn kéo) | DEC-178 | Approved |
| [CHG-0067](changes/CHG-0067-approve-u07-onboarding/proposal.md) | SPEC-U07 | Duyệt SPEC-U07 v0.2 (đóng Q-U07-01…08, 4 bước wizard, 5 command U07) | DEC-179 | Approved |
| [CHG-0113](changes/CHG-0113-d02-signing-decisions/proposal.md) | SPEC-D02 | Duyệt chính sách ký cho mọi kênh phát hành | DEC-131, DEC-180 | Approved |
| [CHG-0114](changes/CHG-0114-d04-license-decisions/proposal.md) | SPEC-D04 | Duyệt chính sách license và bố cục LRQ1 | DEC-135…DEC-141, DEC-181 | Approved |
| [CHG-0115](changes/CHG-0115-d05-approve-terraform-infra/proposal.md) | SPEC-D05 | Duyệt thiết kế Terraform và cổng triển khai | DEC-141…DEC-143, DEC-182 | Approved |

## Thứ tự viết đề xuất tiếp theo (theo master plan §3)
1. Sprint 0: duyệt F00–F06 (Gate S1/S2); chạy spike F01–F03 (D3–D5).
2. Trước Sprint 1 kết thúc: P03, P04, P05, U02 (Draft→Approved).
3. Trước Sprint 2 kết thúc: P06–P12, U03. Xem bảng sprint trong `05_IMPLEMENTATION_MASTER_PLAN.md` §3.

## Mâu thuẫn tài liệu cần xử lý (phát hiện khi viết F00–F03)
Chi tiết ở mục "Câu hỏi mở" của từng spec: tên manifest model; ADR-004 tĩnh vs DLL; ADR-005/ADR-006 đã Accepted nhưng spike cần ADR mới; BiSeNet còn trong 04_AI_SUBSYSTEM/IMP-AI-006/PROJECT_BRIEF tech stack; phiên bản crate trong 01_REPO_STRUCTURE lệch BOM; tên workflow/đường dẫn công cụ; 3 biến thể key tooltip; `ORT_VERSION 1.20.1` vs `ort 2.0.0-rc.15`; RTM chưa có cột SPEC; tên event preview (`dev://preview-frame` vs `preview://frame`).


> **Cập nhật 2026-12-16:** các mâu thuẫn trên đã được chốt trong `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (DEC-001..028). Khi spec chuyển Review, tác giả đóng câu hỏi mở tương ứng bằng tham chiếu DEC.
