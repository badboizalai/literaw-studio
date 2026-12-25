# 04 — Spec Map: toàn bộ feature spec của LiteRAW 1.0

| Mục | Nội dung |
|---|---|
| Mục đích | Danh sách **mọi spec** cần viết → duyệt → implement → verify, theo thứ tự phụ thuộc. Đây là "xương sống" của plan implement spec-driven |
| Chủ sở hữu | Tech Lead (A) · PM (theo dõi) · Opus agent (soạn nháp) |
| Liên quan | `01_SDD_METHODOLOGY.md`, `05_IMPLEMENTATION_MASTER_PLAN.md`, `specs/constitution.md`, `03-requirements/04_RTM.md`, `07-engineering/04_IMPLEMENTATION_PLAN.md` (IMP-xxx = task cấp thấp) |

**Quy ước:** `SPEC-<nhóm><số>`; mỗi spec → thư mục `specs/features/SPEC-xxx-<slug>/` gồm `spec.md`, `plan.md`, `contracts/`, `tasks.md`, `verification.md`. Cột **Exec-spec** = thứ biến spec thành kiểm tra tự động (golden image, property test, contract test, benchmark, E2E). Cột **Agent** = gợi ý định tuyến: O = Opus (viết spec/plan/review), S = Sonnet (implement), H = Haiku (test boilerplate, dịch chuỗi).

## Nhóm F — Foundation (Sprint 0–1)
| ID | Tên | FR/NFR | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|---|
| SPEC-F00 | Monorepo, toolchain, CI skeleton, constitution checks | NFR maint. | — | CI xanh, spec-lint, cargo-deny | O/S | S0 |
| SPEC-F01 | Spike & ADR: LibRaw build MSVC (Actions) + WSL dev | RISK-001 | F00 | Build artefact chạy decode 5 file | S | S0 |
| SPEC-F02 | Spike & ADR: Preview sink (WebView2 SharedBuffer vs custom protocol vs native surface) | BLK-010 | F00 | Benchmark latency p95 | S | S0 |
| SPEC-F03 | Spike & ADR: ONNX Runtime DirectML via `ort` + CPU fallback | RISK-005 | F00 | Chạy 1 model trên 3 GPU | S | S0 |
| SPEC-F04 | Typed IPC contracts (tauri-specta), error model, events | API contracts | F00 | Contract test TS↔Rust | S | S1 |
| SPEC-F05 | i18n framework vi/en runtime + key lint + tooltip component skeleton | FR i18n, tooltip | F00 | Key-parity test, lint no-hardcoded-string | S/H | S1 |
| SPEC-F06 | Logging, tracing, crash handler, diagnostics bundle | FR crash | F00 | Unit + manual crash test | S | S1 |

## Nhóm P — Pipeline lõi (Sprint 1–3)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-P01 | RAW decode + metadata + embedded preview (7 hãng) | F01 | Integration test mỗi hãng; fuzz parser | S | S1 |
| SPEC-P02 | Processing graph, parameter model, node cache, invalidation | F04 | Property test (cache đúng), bench | O/S | S1–S2 |
| SPEC-P03 | Demosaic GPU (RCD/`hq` Menon 2007 clean-room Bayer, Markesteijn X-Trans) | P01,P02 | Golden (ΔE vs reference), bench | S | S2 |
| SPEC-P04 | Color pipeline: camera matrix/DCP, working space Rec.2020 linear, output ICC (lcms2) | P03 | ColorChecker ΔE00, CPU≈GPU | O/S | S2 |
| SPEC-P05 | WB + Exposure + Tone (HL/Sh/W/B local tone) + Presence (Texture/Clarity/Dehaze/Vib/Sat) | P04 | Golden + property (monotonic) | S | S2 |
| SPEC-P06 | Tone curve (parametric + point, RGB/R/G/B) | P05 | Property (monotonic, endpoints) | S/H | S3 |
| SPEC-P07 | HSL/Color mixer 8 band + Color grading 3-way | P05 | Golden + property (band weights sum) | S | S3 |
| SPEC-P08 | Profile & LUT (.cube 3D/1D, Hald) | P04 | Round-trip test, golden | S | S3 |
| SPEC-P09 | Detail: sharpening + NR cổ điển | P05 | Golden, bench | S | S3 |
| SPEC-P10 | Optics: lensfun distortion/vignette/CA + Geometry crop/rotate | P04 | Golden grid chart | S | S3 |
| SPEC-P11 | Preview pyramid, tile export, memory budget | P02,F02 | Bench RAM/latency (NFR) | O/S | S3 |
| SPEC-P12 | Export encoders (JPEG/TIFF/PNG, HEIF/AVIF Should) + metadata + ICC embed | P11 | Integration, ΔE preview≈export | S | S3 |
| SPEC-P13 | Sidecar `.literaw.json` (schema, version, migration, autosave) + History/Snapshot | F04 | JSON Schema validate, migration tests | S/H | S2–S3 |
| SPEC-P14 | Non-RAW codecs (FR-002, IMP-RAW-005/006, TC-INT-RAW-018): JPEG/TIFF/PNG/WebP/HEIF decode | P01 | Round-trip, fuzz decode, ICC giữ nguyên | S | S3 |

## Nhóm M — Mask, AI & Heal (Sprint 4–5)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-M01 | Mask engine: brush, linear, radial, range (luma/color), combine ops, feather | P02 | Property + golden | S | S4 |
| SPEC-M02 | AI runtime: model registry, download CDN + sha256, VRAM budget, license gate | F03 | Contract + license-gate CI | O/S | S4 |
| SPEC-M03 | Face detection + landmarks (MediaPipe) | M02 | Accuracy on test set (IoU/NME) | S | S4 |
| SPEC-M04 | Face/skin parsing (model thương mại hợp lệ — giải BLK-008) | M02,M03 | mIoU per class, tông da bias test | O/S | S4 |
| SPEC-M05 | Subject / sky / person segmentation masks | M02 | mIoU, latency | S | S4 |
| SPEC-M06 | Heal / Clone (PatchMatch/Poisson) + Remove AI (LaMa) | M01,M02 | Golden + user review | S | S5 |

## Nhóm R — Retouch (Sprint 5–6)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-R01 | Skin smoothing 4 mode: high-pass, frequency separation, neutral-gray D&B tự động, AI (sau) | M04 | **TRS metric**, golden, BAP | O/S | S5 |
| SPEC-R02 | Blemish detect + auto heal; wrinkle/dark-circle reduction | M04,M06 | Precision/recall blemish, BAP | S | S5–S6 |
| SPEC-R03 | Skin tone unify, cool-white/warm-white, redness removal | M04,P07 | Skin hue/C* targets, ΔE face-neck | S | S6 |
| SPEC-R04 | Eyes (brighten, vessels), teeth whiten, lips | M04 | Golden, guardrail | S | S6 |
| SPEC-R05 | Face-aware liquify (landmark mesh warp, MLS) | M03 | Displacement %, line-bend metric | O/S | S6 |
| SPEC-R06 | Beauty guardrails engine G-01..G-11 + Context Profile defaults | R01–R05 | Unit per rule, E2E warning | S | S6 |
| SPEC-R07 | Body reshape (Could) | M05 | — | S | v1.1 |

## Nhóm L — Look, Preset, Effects (Sprint 7)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-L01 | Preset engine (JSON schema, Amount 0–200 nội suy, skin_protect) | P05–P08 | Property (Amount 0 = identity, 100 = preset) | S | S7 |
| SPEC-L02 | Import Lightroom/ACR `.xmp` (crs:*) mapping | L01 | Mapping table tests, sample presets tự tạo | S | S7 |
| SPEC-L03 | Effects: grain, vignette, glow/bloom, halation, light rays, light leak | P05 | Golden | S | S7 |
| SPEC-L04 | Context Profiles UI + 15 profile + trend pack ≥ 30 preset (đã qua §4.4) | L01,R06 | BAP rút gọn | O/S + TC | S7 |
| SPEC-L05 | Lens blur theo depth (Should) | M05 | Golden | S | v1.1 |

## Nhóm U — App & UX (Sprint 2–9, song song)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-U01 | App shell, layout, panels, modes One-click/Cơ bản/Chuyên sâu | F04,F05 | Component tests, E2E | S | S2 |
| SPEC-U02 | Library: folder browse, thumbnails cache (SQLite), rating/flag, compare | P01 | E2E, bench 1000 ảnh | S | S2–S3 |
| SPEC-U03 | Develop panels + controls (slider reset, numeric, histogram, curve editor, color wheels) | P05–P10 | Component + E2E | S | S3–S4 |
| SPEC-U04 | Before/after, zoom 100%, mask overlay | F02,M01 | E2E | S | S4 |
| SPEC-U05 | Tooltip system 3 tầng + content catalog binding | F05 | Test: mọi control có key; snapshot | S/H | S4–S8 |
| SPEC-U06 | In-app user guide viewer (markdown vi/en, search, deep link) | F05 | E2E deep-link | S | S8 |
| SPEC-U07 | Onboarding (chọn ngôn ngữ, ngữ cảnh, GPU check, tour) | U01 | E2E | S | S8 |
| SPEC-U08 | Batch: copy/paste/sync, group-by-person (face embedding, hoãn v1.x — CHG-0065), batch export queue | P12,M03 | E2E 200 ảnh, bench | S | S8 |
| SPEC-U09 | Settings, GPU selection, cache mgmt, shortcuts | U01 | E2E | S/H | S8 |

## Nhóm D — Distribution & Ops (Sprint 8–11)
| ID | Tên | Phụ thuộc | Exec-spec | Agent | Sprint |
|---|---|---|---|---|---|
| SPEC-D01 | NSIS installer vi/en, file association, WebView2, portable zip | all | Installer test matrix | S | S8–S9 |
| SPEC-D02 | Code signing (Azure Trusted Signing/EV) trong CI | D01 | Signature verify job | S | S9 |
| SPEC-D03 | Auto-update (Tauri updater, minisign, channels, rollback) | D01 | Mock server integration | S | S9 |
| SPEC-D04 | License offline ed25519 + trial + activation API (Worker) | D01 | Crypto unit tests | O/S | S8–S9 |
| SPEC-D05 | Terraform infra (R2, CDN, Worker, Sentry) | D03,D04 | `terraform validate/plan` CI | S | S8 |
| SPEC-D06 | Telemetry opt-in + privacy | F06 | Unit: no PII payload | S | S9 |
| SPEC-D07 | Third-party notices + SBOM (CycloneDX) | all | SBOM job | H | S10 |

**Tổng:** 7 F + 14 P + 6 M + 7 R + 5 L + 9 U + 7 D = **55 spec**. Spec chưa thuộc 1.0 (R07, L05) giữ ở trạng thái Draft.

## Đồ thị phụ thuộc chính
```mermaid
flowchart LR
  F00-->F01-->P01-->P03-->P04-->P05
  F00-->F02-->P11
  F00-->F03-->M02-->M03-->M04-->R01
  F00-->F04-->P02-->P03
  F00-->F05-->U05
  P02-->P13
  P05-->P06 & P07 & P09 & L03
  P04-->P08 & P10
  P07-->L01-->L02 & L04
  M04-->R02 & R03 & R04
  M03-->R05
  R01 & R02 & R03 & R04 & R05-->R06-->L04
  M01-->M06-->R02
  P11-->P12-->U08
  P12-->D01-->D02 & D03 & D04
  D03 & D04-->D05
```
**Đường găng (critical path):** F00 → F01 → P01 → P03 → P04 → P05 → P07 → L01 → L04 (look) và F03 → M02 → M03 → M04 → R01 → R06 → L04 (retouch). Hai nhánh hội tụ tại **L04** (S7) — mọi trễ ở M04 (BLK-008) đẩy lùi beta.
