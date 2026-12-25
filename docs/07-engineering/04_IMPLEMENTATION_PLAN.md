# 04 — Implementation Plan (task breakdown IMP-xxx)

- **Mục đích:** Phân rã công việc theo module từ foundation đến release, có phụ thuộc, ước lượng, vai trò, sprint và Definition of Done.
- **Phạm vi:** 24 tuần (12 sprint × 2 tuần), 7 vai trò theo PROJECT_BRIEF.
- **Chủ sở hữu:** Tech Lead + PM
- **Trạng thái:** Draft
- **Liên kết:** [PROJECT_BRIEF](../PROJECT_BRIEF.md), [01_REPO_STRUCTURE](01_REPO_STRUCTURE.md), [02_IMAGE_PIPELINE](../04-architecture/02_IMAGE_PIPELINE.md), [05_API_CONTRACTS](05_API_CONTRACTS.md)

## 0. Quy ước
- **Vai trò:** `PM`, `BA`, `TL` (Tech Lead/Core Rust-GPU), `IMG` (Imaging/Color Scientist), `AIR` (AI/Retouch Engineer), `FE` (Frontend/UX Engineer), `QA` (QA/Release), `TC` (Trend Curator, bán thời gian).
- **Ước lượng:** ngày-người (d), gồm code + test + review; chưa gồm rủi ro (buffer 20% ở §9).
- **Phase ↔ tuần ↔ sprint:** P0 w1–3 (S1–S2); P1 w4–7 (S2–S4); P2 w8–10 (S4–S5); P3 w11–14 (S6–S7); P4 w15–16 (S8); P5 w17–19 (S9–S10); P6 w20–22 (S10–S11); P7 w23–24 (S12). Cột "Sprint" là sprint **kết thúc** dự kiến.
- **Tests bắt buộc chung (mọi task code):** unit test; clippy/eslint sạch; i18n vi+en nếu có chuỗi UI; tài liệu API nếu đổi command. Ký hiệu DoD: **U**=unit, **P**=proptest, **G**=golden image, **I**=integration, **E**=e2e (Playwright/tauri-driver), **B**=benchmark, **S**=snapshot (insta), **F**=fuzz, **M**=manual QA checklist.

## 1. FND — Foundation & hạ tầng (Phase 0–1)
| ID | Task | Dep | d | Role | Ph/Sp | Definition of Done |
|---|---|---|---|---|---|---|
| IMP-FND-001 | Khởi tạo monorepo, Cargo workspace, pnpm, rust-toolchain, lint config, lefthook, commitlint | – | 2 | TL | P0/S1 | `cargo check --workspace`, `pnpm i`, hook chạy; README dev |
| IMP-FND-002 | CI cơ bản (Linux): fmt, clippy, nextest, deny, audit, eslint, vitest, i18n-check stub | 001 | 2 | QA | P0/S1 | PR xanh trên main; cache sccache; <10 phút |
| IMP-FND-003 | CI Windows: build Tauri NSIS smoke (windows-latest) + artefact | 001 | 3 | QA | P0/S2 | tạo `.exe` cài chạy được, mở cửa sổ trống; artefact upload |
| IMP-FND-004 | Dev env WSL doc + script `tools/dev-setup.sh` kiểm chứng trên máy sạch | 001 | 1.5 | TL | P0/S1 | 2 dev khác nhau dựng được trong ≤ 60 phút; M |
| IMP-FND-005 | Git LFS + testdata bộ RAW/JPEG ban đầu (≥ 12 RAW 6 hãng, có giấy phép) + manifest | 001 | 2 | IMG | P0/S2 | `testdata/MANIFEST.md` có nguồn/license; CI pull được |
| IMP-FND-006 | `literaw-testkit`: golden compare (ΔE2000, SSIM), WARP/lavapipe adapter, fixtures | 001 | 3 | IMG | P0/S2 | U trên 34 cặp ΔE chuẩn Sharma; golden flow chạy CI |
| IMP-FND-007 | Rust (`schemars`) là nguồn sự thật; `tools/gen-schema` sinh `params.schema.json` + TS `.d.ts` + tooltip keys (Q-P05-13) | 001 | 3 | TL | P1/S3 | S snapshot output; sinh types UI; CI kiểm file sinh up-to-date |
| IMP-FND-008 | Logging/tracing, panic hook, crash dir, error enum framework, `IpcError` | 001 | 2 | TL | P1/S3 | U; panic test ghi dump đã scrub PII |
| IMP-FND-009 | Benchmark harness (criterion + FPS/RAM script Windows) + dashboard JSON | 003 | 3 | QA | P1/S4 | `nightly-bench.yml` xuất JSON; ngưỡng hồi quy ±10% |
| IMP-FND-010 | Terraform skeleton (R2 bucket, Worker, DNS) chỉ cho môi trường dev | – | 2 | QA | P6/S11 | `terraform plan` sạch; không secret trong state |

## 2. RAW — Decode (Phase 1)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-RAW-001 | `literaw-raw-sys`: submodule LibRaw, build.rs (cc), bindgen, cross cfg | FND-001 | 4 | TL | P1/S2 | build Linux + MSVC (CI); U gọi `libraw_version`; **blocker BLK-ARCH-02 giải quyết** |
| IMP-RAW-002 | `literaw-raw`: RAII wrapper, open_buffer/unpack, metadata (camera, lens, WB, matrix, black/white, CFA pattern) | 001 | 4 | TL | P1/S3 | I trên ≥ 12 RAW đủ hãng (RAF Bayer/X-Trans, ARW, CR2/CR3, NEF, RW2, ORF, DNG); S metadata snapshot |
| IMP-RAW-003 | Embedded JPEG/thumbnail extraction + orientation | 002 | 2 | TL | P1/S3 | I tách preview nhúng ≤ 120 ms/ảnh 24MP (hiển thị ≤ 300 ms, PERF-02) (Q-P01-06); hiển thị đúng hướng |
| IMP-RAW-004 | Trait `RawDecoder` + feature `rawler` backend thử nghiệm + so sánh A/B | 002 | 3 | TL | P2/S5 | báo cáo A/B mosaic equality; không bắt buộc ship |
| IMP-RAW-005 | Non-RAW codecs: JPEG(turbojpeg), TIFF, PNG, WebP decode+encode, ICC/EXIF đọc | FND-001 | 4 | TL | P1/S3 | U round-trip; I ICC giữ nguyên; F fuzz decode 30 phút |
| IMP-RAW-006 | HEIF/HEIC (libheif) decode/encode, AVIF export | 005 | 3 | TL | P5/S9 | I mẫu iPhone HEIC; giới hạn bộ nhớ |
| IMP-RAW-007 | lensfun integration (DB, tìm lens theo EXIF, hệ số vignette/CA/distortion) | 002 | 3 | IMG | P2/S4 | U ≥ 10 lens phổ biến; fallback không có profile |
| IMP-RAW-008 | Fuzz target LibRaw wrapper + giới hạn kích thước/timeout | 002 | 2 | QA | P6/S10 | F 1h không panic/leak; ASan job |
| IMP-RAW-009 | Bộ test camera: bảng hỗ trợ + danh sách không hỗ trợ + thông báo lỗi i18n | 002 | 2 | QA | P1/S4 | E_DECODE_UNSUPPORTED_CAMERA hiển thị đúng vi/en |

## 3. GPU — wgpu & shaders (Phase 1–2)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-GPU-001 | `GpuContext`: adapter select, limits probe, features (f16), device-lost recovery, CPU-fallback flag | FND-001 | 4 | TL | P1/S2 | I trên NVIDIA/AMD/Intel + lavapipe; U recovery mô phỏng |
| IMP-GPU-002 | Buffer/Texture pool, staging, readback async, VRAM accounting | 001 | 4 | TL | P1/S3 | U/B; không leak (test 1000 vòng); VRAM counter đúng |
| IMP-GPU-003 | `PassBuilder` + WGSL template/override + naga validate trong build.rs | 001 | 3 | TL | P1/S3 | S reflect; lỗi shader = lỗi build |
| IMP-GPU-004 | N01 black/white level + normalise (Bayer & X-Trans) | 003, RAW-002 | 2 | IMG | P1/S3 | G so với LibRaw `raw2image` ±1 LSB |
| IMP-GPU-005 | N04 demosaic RCD (Bayer) + half-size | 004 | 5 | IMG | P1/S3 | G: CPSNR ground-truth (AC-P03-03), so LibRaw chỉ để báo cáo (Q-P03-08); B ≤ 10 ms @24MP dGPU |
| IMP-GPU-006 | N04 demosaic `hq` (Menon 2007 clean-room; `amaze` chỉ là alias khi nạp) (Bayer) | 005 | 6 | IMG | P2/S4 | G; B ≤ 25 ms |
| IMP-GPU-007 | N04 Markesteijn 1-pass & 3-pass (X-Trans) | 004 | 8 | IMG | P2/S5 | G: CPSNR ground-truth (AC-P03-03), so LibRaw X-Trans chỉ để báo cáo (Q-P03-08); không worm artefact; B ≤ 90 ms |
| IMP-GPU-008 | N05/N06/N07/N09/N11/N12 point-op shaders + "Color Mega-Pass" fusion | 003, COL-002 | 6 | IMG | P1/S4 | P identity ở tham số trung tính; G mỗi node; fusion = unfused (ΔE<0.05) |
| IMP-GPU-009 | N08 tone local: guided filter + local Laplacian (pyramid) | 003 | 8 | IMG | P2/S5 | G; halo score < ngưỡng; B LLF @L2 ≤ 15 ms, @L0 24MP ≤ 150 ms, Tier B (Q-P05-11); tile consistency |
| IMP-GPU-010 | N10 texture/clarity/dehaze | 009 | 5 | IMG | P2/S5 | G; skin_protect hoạt động |
| IMP-GPU-011 | N03 denoise cổ điển (wavelet à trous, noise model theo ISO) | 003 | 5 | IMG | P2/S5 | G đo PSNR vs ảnh sạch tổng hợp; B ≤ 30 ms |
| IMP-GPU-012 | N13 3D LUT tetrahedral + film curve + skin-aware | COL-004 | 4 | IMG | P4/S8 | G ΔE ≤ 0.1 vs tham chiếu; Δhue da ≤ 8° test |
| IMP-GPU-013 | N16 effects (grain, vignette, glow/halation) | 003 | 5 | IMG | P4/S8 | G; grain nhất quán giữa preview/export |
| IMP-GPU-014 | N17 geometry (crop/rotate/perspective + distortion lens, Lanczos) | 003, RAW-007 | 4 | TL | P2/S5 | G; không viền đen; sai số hình học < 0.3 px |
| IMP-GPU-015 | N18 output transform + gamut mapping (Oklab) + dither | COL-003 | 3 | IMG | P2/S5 | G sRGB/P3/AdobeRGB; ΔE ≤ 0.5 vs lcms2 |
| IMP-GPU-016 | N19 sharpen + resize | 015 | 3 | IMG | P2/S5 | G; không halo; B ≤ 10 ms |
| IMP-GPU-017 | Histogram/clipping compute + readback nhỏ | 002 | 2 | TL | P1/S4 | I; ≤ 1 ms; khớp CPU |
| IMP-GPU-018 | CPU fallback cho preview (rayon) các node cốt lõi | 008 | 8 | TL | P5/S10 | G CPU≈GPU (ΔE ≤ 0.3); chạy khi không có GPU |
| IMP-GPU-019 | Tối ưu hiệu năng: profiling (tracy), workgroup tuning theo vendor, shader cache | 009 | 6 | TL | P5/S9 | B đạt mục tiêu FPS (01 §5.2) trên máy mục tiêu |
| IMP-GPU-020 | Spike `native-surface` (Mode A) + so sánh với Mode B | UI-003 | 5 | TL | P5/S10 | báo cáo benchmark; quyết định giữ/bỏ (ADR cập nhật) |

## 4. COL — Color science (Phase 1–4)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-COL-001 | Ma trận, Bradford, ProPhoto/sRGB/P3/Adobe/Rec2020, ΔE2000 (`literaw-color`) | FND-001 | 3 | IMG | P1/S2 | U vs bảng chuẩn; 34 cặp Sharma |
| IMP-COL-002 | Camera matrix interpolation (DNG) + WB temp/tint → multipliers | RAW-002, 001 | 4 | IMG | P1/S3 | G ColorChecker: mean ΔE00 ≤ 4.0 |
| IMP-COL-003 | ICC output (lcms2/moxcms) + embed + đọc ICC màn hình Windows | 001 | 4 | IMG | P2/S5 | I; kết quả khớp lcms2 ≤ 0.5; M kiểm màn hình P3 |
| IMP-COL-004 | `.cube` parser (1D ≤ 65 536, 3D ≤ 129) / tetrahedral resampler (> 65 → 65³) / CPU ref, lưu f32 native tới 65³ (bỏ `.lut33`, DEC-060) | 001 | 3 | IMG | P1/S4 | U/F fuzz parser; ΔE ≤ 0.1 |
| IMP-COL-005 | DCP parser (HueSatMap, LookTable, ForwardMatrix) | 002 | 5 | IMG | P2/S5 | I 5 DCP thật; G profile on/off |
| IMP-COL-006 | Profile `vn_neutral` + `vn_portrait_soft` (đo chart, script tools/profile-gen) | 002, 005 | 8 | IMG | P4/S8 | ΔE ColorChecker ≤ 3.0; da Á review bởi TC+QA |
| IMP-COL-007 | Film simulation library 12 look gốc (tên trung tính) + tham số | GPU-012 | 8 | IMG+TC | P4/S8 | review thẩm mỹ; không dùng LUT hãng; legal checked |
| IMP-COL-008 | Skin locus/hue-band estimator + test set da (60 ảnh) | 001 | 4 | IMG | P4/S8 | Δhue ≤ 8° report |
| IMP-COL-009 | Soft-proof (v1) | 003 | 3 | IMG | P5/S10 | M |

## 5. PIPE — Core graph, params, cache, history (Phase 1–2)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-PIPE-001 | `ParamStore` typed + patch/diff + validate (sinh từ schema) | FND-007 | 4 | TL | P1/S3 | P random patch round-trip; S |
| IMP-PIPE-002 | `HistoryStack` JSON-patch + coalesce + snapshots + undo/redo | 001 | 4 | TL | P1/S3 | P undo∘redo = id; U coalesce 800 ms |
| IMP-PIPE-003 | `PipelineGraph` DAG + PathToNodeMap + dirty propagation | 001 | 4 | TL | P1/S3 | U thứ tự dirty; S graph dump |
| IMP-PIPE-004 | `NodeCache` LRU theo bytes + key blake3 + VRAM budget | GPU-002, 003 | 4 | TL | P1/S4 | U eviction; P hit khi params quay lại; B |
| IMP-PIPE-005 | `RenderScheduler` latest-wins, cancellation, quality levels | 003, 004 | 5 | TL | P1/S4 | I race test 1000 patch; hủy ≤ 1 pass |
| IMP-PIPE-006 | Preview pyramid + viewport/ROI + 100% tile cache | 005 | 5 | TL | P1/S4 | I; mở RAW → preview < 1.5 s (B) |
| IMP-PIPE-007 | `TileExporter` (halo, global passes, 3-stage pipeline) | 005, GPU-009 | 8 | TL | P5/S9 | G tile vs full ΔE ≤ 0.3 @24/61/102MP; VRAM ≤ 0.45 GB |
| IMP-PIPE-008 | Auto tone / auto WB (stat-based) | GPU-008 | 4 | IMG | P2/S5 | G; M 50 ảnh |
| IMP-PIPE-009 | `SessionManager` (≤3 session, LRU) + autosave debounce | 002 | 3 | TL | P1/S4 | I; không mất dữ liệu khi kill process (test) |
| IMP-PIPE-010 | Memory budget enforcement (02 §7) + chế độ tiết kiệm | 004 | 3 | TL | P5/S9 | B RAM ≤ budget 24/61/102MP |

## 6. IO — Sidecar, cache, settings, preset (Phase 1–5)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-IO-001 | Sidecar read/write atomic, sparse, `.bak`, lock, forward-compat | FND-007 | 4 | TL | P1/S3 | S fixtures; U corrupt file recover; I kill-during-write |
| IMP-IO-002 | Migration framework + fixtures v1 | 001 | 2 | TL | P1/S3 | S mỗi version; mở version mới → read-only |
| IMP-IO-003 | SQLite index/thumbs (rusqlite, WAL, writer thread), schema + migration | FND-001 | 4 | TL | P1/S4 | U; I scan 10k ảnh < 10 s lần đầu (thumb nền) |
| IMP-IO-004 | Folder scanner + FS watcher + fast_hash relink | 003 | 4 | TL | P1/S4 | I đổi tên/xóa/thêm file; không treo UI |
| IMP-IO-005 | Thumbnail generator (embedded JPEG → fallback demosaic half) song song | RAW-003, 003 | 4 | TL | P1/S4 | B lần đầu ≥ 50 thumb/s (1 000 thumb ≤ 20 s), từ cache SQLite ≥ 150/s (DEC-024); RAM ≤ 300MB |
| IMP-IO-006 | Settings file + defaults + validate | FND-001 | 2 | TL | P1/S3 | U |
| IMP-IO-007 | Export encoders: JPEG/TIFF/PNG/WebP + metadata (EXIF/ICC/XMP) + strip GPS | RAW-005 | 4 | TL | P5/S9 | I metadata đúng; M mở trên PS/LR |
| IMP-IO-008 | Preset engine: schema, amount scaling, includes, pack | IO-001 | 4 | TL | P4/S8 | P amount 0 = neutral; U range clamp |
| IMP-IO-009 | `.xmp` importer data-driven (`xmp_map.toml`) + ImportReport | 008 | 6 | TL | P2/S5 | S 30 xmp; ΔE vs LR export ≤ 6 (nếu có tham chiếu) |
| IMP-IO-010 | `.xmp` exporter (mapped subset) | 009 | 3 | TL | P5/S9 | I import-export-import ổn định |
| IMP-IO-011 | Copy/paste/sync settings, virtual copies (v1) | PIPE-002 | 3 | TL | P5/S9 | I |

## 7. MSK — Masks & local adjustments (Phase 2)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-MSK-001 | Mask model (sidecar), atlas, combine add/sub/intersect | PIPE-001 | 3 | TL | P2/S4 | U/S |
| IMP-MSK-002 | Brush rasterizer GPU (flow, feather, erase, auto-mask edge-aware) | GPU-003 | 6 | TL | P2/S5 | G; B ≤ 3 ms/stroke |
| IMP-MSK-003 | Linear/Radial gradient masks (shader) | 001 | 3 | TL | P2/S4 | G |
| IMP-MSK-004 | Luminance/Color range masks + guided refine | 001 | 4 | IMG | P2/S5 | G |
| IMP-MSK-005 | N14 local adjustment shader (exposure,… clarity, dehaze) | 001, GPU-010 | 6 | IMG | P2/S5 | G; B 8 mask ≤ 8 ms @L2 |
| IMP-MSK-006 | AI masks wiring (subject, sky, person, face parts) + refine brush | AI-006 | 4 | AIR | P3/S6 | E; cache mask |
| IMP-MSK-007 | Mask overlay UI (đỏ/ trắng đen), danh sách mask, rename, invert, opacity | UI-006 | 5 | FE | P2/S5 | E; i18n; a11y |

## 8. AI — Subsystem (Phase 2–3)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-AI-001 | `ort` + DirectML packaging, `InferenceBackend`, CPU fallback, session pool | FND-001 | 5 | AIR | P2/S4 | I Win CI chạy model nhỏ DML; U CPU |
| IMP-AI-002 | ModelRegistry (schema, validate), license gate CI check | 001 | 3 | AIR | P2/S4 | U; CI fail khi thiếu gate |
| IMP-AI-003 | Downloader (resume, sha256, retry), UI event, offline pack | 002 | 4 | AIR | P3/S6 | I mock CDN; tamper test; hủy/resume |
| IMP-AI-004 | VramBudgeter (DXGI) + lập lịch + unload idle | 001 | 4 | AIR | P3/S6 | I mô phỏng VRAM thấp; B |
| IMP-AI-005 | Face detection + landmarks (MediaPipe→ONNX) + post-process | 001 | 5 | AIR | P3/S6 | G landmark error ≤ 3% IOD vs ref; license gate |
| IMP-AI-006 | Face/skin parsing Track A: MediaPipe Selfie Multiclass + polygon Face Landmarker + guided filter (DEC-004) | 001 | 5 | AIR | P3/S6 | mIoU ≥ 0.80 skin trên tập VN; **BLK-AI-01 license** |
| IMP-AI-007 | Subject/sky segmentation (MODNet/BiRefNet-lite/SAM2 tiny) | 001 | 6 | AIR | P3/S7 | mIoU; B ≤ 400 ms dGPU |
| IMP-AI-008 | LaMa inpaint ROI + blend | 001 | 5 | AIR | P3/S7 | G; ROI 512² ≤ 600 ms dGPU |
| IMP-AI-009 | AI denoise (NAFNet/SCUNet) tile + hủy | 001 | 6 | AIR | P5/S9 | G PSNR; ISO 6400 ảnh mẫu |
| IMP-AI-010 | Blemish detector: dataset consent, label, train YOLOX-nano/seg nhỏ, int8 | 005 | 10 | AIR | P3/S7 | precision ≥ 0.85/recall ≥ 0.75 trên tập VN |
| IMP-AI-011 | Quantization pipeline (fp16/int8) + `tools/model-qa` | 002 | 4 | AIR | P3/S7 | CI model-qa so fp32/16/8 |
| IMP-AI-012 | Result cache (zstd mask) + invalidation + UI xóa cache | 004 | 2 | AIR | P3/S7 | U |
| IMP-AI-013 | AI worker process cách ly (v1.1 tùy chọn) | 001 | 6 | AIR | P6/S11 | I crash driver mô phỏng không kéo app |

## 9. RET — Retouch (Phase 3)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-RET-001 | Skin smoothing A (guided/high-pass, L-only, edge-protect) | AI-006, GPU-003 | 5 | AIR | P3/S6 | G; TRS ≥ 0.75 (Light) |
| IMP-RET-002 | Frequency separation B + skin evening | 001 | 5 | AIR | P3/S6 | G; ΔE da ≤ 4 |
| IMP-RET-003 | Neutral-gray D&B tự động (C) + khối mặt | 001 | 5 | AIR | P3/S7 | G; review retoucher |
| IMP-RET-004 | Heal/Clone brush (patch + Poisson) | MSK-002 | 6 | AIR | P3/S6 | G; B ≤ 40 ms |
| IMP-RET-005 | Blemish auto: detect → proposals → inpaint (patch+LaMa) | AI-008, 010, 004 | 6 | AIR | P3/S7 | G; UI chọn/bỏ; giữ nốt ruồi |
| IMP-RET-006 | Eye brighten, red-eye vessels, dark circles | AI-005, 006 | 5 | AIR | P3/S7 | G; cap ΔL |
| IMP-RET-007 | Teeth whitening | AI-006 | 3 | AIR | P3/S7 | G |
| IMP-RET-008 | Liquify engine: MLS/TPS field, sliders map, GPU warp | AI-005 | 8 | AIR | P3/S7 | U MLS identity; G; B ≤ 8 ms; bất đối xứng ≤ 2% |
| IMP-RET-009 | Liquify manual brush (push/pinch/bloat/reconstruct) | 008 | 5 | AIR | P3/S7 | E; sidecar delta grid |
| IMP-RET-010 | Guardrail metrics (TRS, plastic, displacement %, ΔE) + panel | 001–008 | 5 | AIR | P3/S7 | U ngưỡng; E UI cảnh báo |
| IMP-RET-011 | Retouch presets 1-click (Light/Natural/Studio, cool/warm white) | 001–003 | 3 | AIR+TC | P3/S7 | review TC; guardrail không vượt mềm |
| IMP-RET-012 | Body reshape (pose landmarks, MLS) | 008 | 8 | AIR | P5/S10 | G; cap ±6% (có thể dời v1.1) |
| IMP-RET-013 | Multi-face & edge cases (kính, nghiêng, trẻ em) bộ test | 008 | 4 | QA | P6/S10 | M checklist 12 mục; không crash |
| IMP-RET-014 | Batch retouch theo nhóm người (cluster mặt cục bộ) | 011 | 5 | AIR | P5/S10 | I; không lưu embedding |

## 10. UI — Shell, canvas, panels (Phase 1–5)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-UI-001 | Scaffold Tauri+Svelte, theme (light/dark), layout 3 vùng, font Việt | FND-001 | 4 | FE | P1/S2 | E smoke; Lighthouse a11y ≥ 90 |
| IMP-UI-002 | **Spike preview Mode B (SharedBuffer) + Mode C**; chọn phương án | GPU-001 | 3 | TL | P1/S2 | báo cáo; **BLK-ARCH-01** đóng |
| IMP-UI-003 | `PreviewSink` + canvas WebGL2 (zoom/pan/fit/100%, loupe, clipping overlay) | 002, PIPE-006 | 8 | FE+TL | P1/S4 | E; pan/zoom 60 FPS; B độ trễ ≤ 40 ms |
| IMP-UI-004 | IPC layer typed (`lib/ipc`), sinh từ 05_API_CONTRACTS, error→i18n | FND-008 | 3 | FE | P1/S3 | U; mock backend cho UI test |
| IMP-UI-005 | Library view: grid ảo hóa (10k ảnh), folder tree, sao/cờ/nhãn, filter | IO-004 | 8 | FE | P1/S4 | E; scroll 60 FPS @10k; RAM ≤ 300MB |
| IMP-UI-006 | Develop panels: Basic (WB/Exp/Tone/Presence), slider component (double-click reset, scrub, nhập số) | 003, 004 | 8 | FE | P1/S4 | E; U; a11y; tooltip hook |
| IMP-UI-007 | Curve editor (RGB/R/G/B, point curve) | 006 | 5 | FE | P2/S5 | U; E |
| IMP-UI-008 | HSL 8 kênh + color picker mục tiêu + Color Grading wheels | 006 | 6 | FE | P2/S5 | U; E |
| IMP-UI-009 | Crop/straighten/aspect overlay + perspective | 003 | 5 | FE | P2/S5 | E |
| IMP-UI-010 | Histogram, RGB readout, clipping toggles, before/after (split, swipe, toggle) | 003 | 4 | FE | P1/S4 | E |
| IMP-UI-011 | **3 tầng UI**: One-click → Cơ bản → Chuyên sâu (ẩn/hiện panel, lưu `ui_level`) | 006 | 5 | FE | P2/S5 | E; test persona |
| IMP-UI-012 | History panel + snapshots + undo/redo shortcuts | PIPE-002 | 3 | FE | P2/S5 | E |
| IMP-UI-013 | Preset browser (thumbnail preview realtime, Amount slider 0–200, favorites, search) | IO-008 | 6 | FE | P4/S8 | E; thumbnail render ≤ 150 ms/preset |
| IMP-UI-014 | Retouch panels (skin, eyes/teeth, liquify handles overlay, guardrail meter) | RET-010 | 8 | FE | P3/S7 | E; trước/sau |
| IMP-UI-015 | Local adjustment tools UI (brush cursor, gradient handles, mask list) | MSK-007 | 5 | FE | P2/S5 | E |
| IMP-UI-016 | Export dialog + queue + tiến độ + hủy | EXP-001 | 4 | FE | P5/S9 | E |
| IMP-UI-017 | Batch UI (sync, apply preset, nhóm người) | EXP-002 | 4 | FE | P5/S10 | E |
| IMP-UI-018 | Settings (ngôn ngữ, màu, hiệu năng, riêng tư, cache, phím tắt, tooltip) | IO-006 | 5 | FE | P5/S9 | E; i18n tức thì |
| IMP-UI-019 | Onboarding lần đầu (chọn ngôn ngữ, consent, tour 5 bước, mở ảnh mẫu) | I18N-002 | 4 | FE | P5/S10 | E; M user test |
| IMP-UI-020 | Keyboard shortcuts system + cheat sheet + tuỳ chỉnh | 006 | 3 | FE | P5/S9 | U; E |
| IMP-UI-021 | Empty/error/loading states, toast, banner degraded | 004 | 3 | FE | P5/S10 | M |
| IMP-UI-022 | Compare view 2–4 ảnh + lọc nhắm mắt/mờ (AI nhẹ) | AI-005 | 6 | FE+AIR | P5/S10 | E |

## 11. I18N — Đa ngôn ngữ
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-I18N-001 | Tích hợp Paraglide, cấu trúc `locales/`, reactive `setLocale` | UI-001 | 3 | FE | P1/S3 | E đổi vi↔en không reload, không restart |
| IMP-I18N-002 | Rule ESLint `no-literal-ui-strings` + `tools/i18n-check` (key đủ, placeholder khớp) | 001 | 4 | FE | P1/S3 | CI fail khi vi phạm; U |
| IMP-I18N-003 | Dịch toàn bộ UI vi (gốc) + en; từ điển thuật ngữ nhiếp ảnh VN (glossary) | 001 | 8 | BA+TC | P1→P5 | review bởi 2 photographer; M soát chính tả |
| IMP-I18N-004 | Định dạng số/ngày/đơn vị theo locale (`Intl`), font fallback, kiểm layout +30% | 001 | 2 | FE | P2/S5 | M ảnh chụp 2 locale |
| IMP-I18N-005 | Message-key mapping cho `IpcError` + test phủ toàn bộ mã lỗi | FND-008 | 2 | FE | P3/S6 | U mọi `code` có key vi+en |
| IMP-I18N-006 | Hạ tầng thêm ngôn ngữ (zh-CN mẫu 20 key) chứng minh khả thi | 001 | 2 | FE | P5/S10 | E |
| IMP-I18N-007 | Tên preset/tag/LUT song ngữ trong preset schema | IO-008 | 1 | FE | P4/S8 | U |

## 12. TIP — Tooltip system (chi tiết mỗi tool khi di chuột)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-TIP-001 | Spec tooltip (nội dung 4 tầng: name/short/detail/tip + range + phím tắt + "khi nào dùng") + mẫu | BA | 2 | BA | P1/S3 | duyệt PM; 5 mẫu |
| IMP-TIP-002 | Component `Tooltip` a11y (hover delay 400 ms (Q-F05-04), focus, `aria-describedby`, Esc đóng, không che control, vị trí tự động, rich content: mini ảnh trước/sau, thang giá trị) | UI-001 | 5 | FE | P1/S4 | U/E: hover+focus+touch; contrast AA; không rò rỉ khi unmount |
| IMP-TIP-003 | Registry tooltip sinh từ schema sinh ra từ Rust (`schemars`) + khóa i18n; lỗi build nếu thiếu | FND-007, I18N-002 | 3 | FE | P2/S5 | CI fail khi thiếu `name/short/detail/tip` |
| IMP-TIP-004 | Viết nội dung tooltip vi+en cho ~160 tool/param (Basic 40, Color 35, Detail 15, Mask 20, Retouch 30, Export 10, khác 10) | 001, 003 | 12 | BA+TC | P2→P5 | review chuyên gia; M test người mới |
| IMP-TIP-005 | Chế độ "Tooltip chi tiết" (Alt+hover/ phím `?` → mở thẳng mục guide) + tắt/bật/độ trễ trong Settings | 002, GUIDE-003 | 2 | FE | P5/S9 | E |
| IMP-TIP-006 | Ảnh minh họa/animation nhỏ cho 30 tool quan trọng (webp ≤ 40KB) | 004 | 6 | TC | P5/S10 | M; tổng assets ≤ 3MB |

## 13. GUIDE — Sổ hướng dẫn tích hợp
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-GUIDE-001 | Cấu trúc nội dung (mục lục, front-matter, anchor theo tool id), `index.json` | BA | 2 | BA | P1/S3 | duyệt |
| IMP-GUIDE-002 | Viewer: render Markdown (marked+DOMPurify), tìm kiếm full-text offline (MiniSearch), mục lục, deep-link, ảnh | UI-001 | 6 | FE | P4/S8 | U sanitize XSS test; E tìm "da mịn" ra kết quả |
| IMP-GUIDE-003 | Liên kết ngữ cảnh: nút `?`/F1 từ panel/tool → mở đúng mục | 002, TIP-003 | 3 | FE | P4/S8 | E mọi tool có anchor hợp lệ (CI check) |
| IMP-GUIDE-004 | Viết nội dung vi (Bắt đầu nhanh; Quy trình chân dung/cưới/kỷ yếu/du lịch; từng tool; Retouch đúng mức; Màu & trend; Xuất ảnh; Phím tắt; FAQ; Sự cố) | 001 | 15 | BA+TC | P4→P6 | ≥ 60 trang; review photographer |
| IMP-GUIDE-005 | Bản dịch en | 004 | 8 | BA | P6/S11 | i18n-check guide parity |
| IMP-GUIDE-006 | Tour tương tác/checklist "bắt đầu" + ảnh mẫu bundle | UI-019 | 3 | FE+TC | P5/S10 | E |
| IMP-GUIDE-007 | Xuất guide PDF offline (tùy chọn) | 004 | 2 | BA | P7/S12 | M |

## 14. EXP — Export & Batch
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-EXP-001 | `JobScheduler` + export queue (priority, concurrency, cancel, retry, resume sau crash) | PIPE-007, IO-007 | 6 | TL | P5/S9 | I hủy giữa chừng; không file dở; B 100 ảnh 24MP |
| IMP-EXP-002 | Batch: copy/paste/sync, apply preset, auto-adjust nhiều ảnh, preset theo nhóm | 001, IO-011 | 5 | TL | P5/S10 | I 500 ảnh; RAM ổn định |
| IMP-EXP-003 | Export presets (web/in/IG/Zalo…), resize, sharpen output, watermark (text/PNG), tên file mẫu | 001 | 4 | FE+TL | P5/S10 | G watermark; E |
| IMP-EXP-004 | Contact sheet/ZIP giao khách (v1.1) | 001 | 3 | TL | P6/S11 | M |
| IMP-EXP-005 | Tether capture (v2 — chỉ spike) | – | 0 | TL | v2 | không thuộc 1.0 |

## 15. LIC / SEC / UPD — License, bảo mật, cập nhật
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-LIC-001 | `literaw-license`: payload/verify ed25519, canonicalization, test vectors | FND-001 | 3 | TL | P5/S9 | U tamper/expired/wrong key; F |
| IMP-LIC-002 | Công cụ phát hành key (CLI offline `tools/license-issuer`) + quy trình HSM/YubiKey | 001 | 3 | QA | P6/S10 | runbook; S |
| IMP-LIC-003 | UI nhập license, trial, trạng thái, deactivate; online activation (Worker) tùy chọn | 001, UI-018 | 5 | FE+TL | P6/S11 | E; offline hoàn toàn chạy |
| IMP-SEC-001 | Tauri capabilities tối thiểu + CSP + command allowlist | UI-001 | 3 | TL | P1/S3 | test CSP chặn fetch ngoài; E |
| IMP-SEC-002 | Telemetry/crash opt-in, scrub PII, outbox viewer, consent flow | UI-019 | 5 | TL | P6/S10 | U scrub đường dẫn; M privacy review (legal) |
| IMP-SEC-003 | Fuzz parser (xmp/cube/sidecar/preset) + giới hạn | IO-009 | 3 | QA | P6/S10 | F 1h sạch |
| IMP-SEC-004 | SBOM, cargo-about notices, license scan, THIRD_PARTY_NOTICES | FND-002 | 2 | QA | P7/S12 | CI artefact |
| IMP-UPD-001 | Tauri updater + minisign key + manifest Worker + kênh stable/beta | FND-003 | 4 | QA+TL | P6/S11 | I cập nhật 1.0.0→1.0.1 trên VM; tamper sig bị từ chối |
| IMP-UPD-002 | Terraform: R2 + CDN + Worker (update/license/model) prod | FND-010 | 4 | QA | P6/S11 | plan/apply staging; rollback doc |

## 16. PKG — Packaging & Release
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-PKG-001 | NSIS config: per-user, ngôn ngữ Việt/Anh, shortcut, file association (RAW/.xmp), uninstall giữ settings (hỏi), WebView2 bootstrapper | FND-003 | 4 | QA | P7/S12 | M cài/gỡ/nâng cấp trên Win10/11 sạch; E |
| IMP-PKG-002 | Đóng gói DLL (LibRaw, ORT, DirectML) + kiểm sha256 + licenses | RAW-001, AI-001 | 2 | QA | P7/S12 | I app chạy trên máy không có VC runtime (bundle vcredist) |
| IMP-PKG-003 | Code signing Authenticode (AzureSignTool/HSM) trong release.yml | PKG-001 | 3 | QA | P7/S12 | signtool verify; SmartScreen test |
| IMP-PKG-004 | `release.yml` end-to-end: tag → build → sign → upload → manifest → changelog → checksum | 003, UPD-001 | 4 | QA | P7/S12 | dry-run phát hành bản RC |
| IMP-PKG-005 | Bản offline installer (WebView2 + models pack tùy chọn) | 001 | 3 | QA | P7/S12 | M |
| IMP-PKG-006 | Kiểm thử cài đặt ma trận (Win10 21H2, Win11, GPU NVIDIA/AMD/Intel, 8/16GB RAM, non-admin, ổ khác C:) | 001 | 4 | QA | P7/S12 | báo cáo; bug blocker = 0 |
| IMP-PKG-007 | Release notes, trang tải, hướng dẫn cài, SmartScreen FAQ | PM | 2 | PM | P7/S12 | M |

## 17. QA — Kiểm thử xuyên suốt & Beta
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-QA-001 | Test plan & ma trận (08-qa), môi trường máy (device lab 6 cấu hình) | FND-002 | 4 | QA | P0/S2 | duyệt |
| IMP-QA-002 | E2E suite Playwright + tauri-driver (mở ảnh, chỉnh, preset, export, đổi ngôn ngữ) | UI-006 | 8 | QA | P2→P5 | chạy trên Windows CI; <15 phút |
| IMP-QA-003 | Golden library: 40 ảnh × 12 preset × 3 profile; pipeline snapshot hàng đêm | FND-006 | 6 | IMG+QA | P4/S8 | nightly; báo cáo ΔE |
| IMP-QA-004 | Performance suite (idle RAM, open time, FPS, export 100 ảnh) so LR Classic | FND-009 | 5 | QA | P5/S10 | báo cáo; đạt NFR hoặc có waiver |
| IMP-QA-005 | Closed Beta: tuyển 30–50 photographer VN, kênh phản hồi, form lỗi, telemetry opt-in | Phase 5 | 8 | PM+QA | P6/S11 | ≥ 30 active; NPS ≥ 40; Top-20 bug triage |
| IMP-QA-006 | Hardening: sửa top bug, crash-free ≥ 99%, perf regression, a11y audit | 005 | 12 | TL+FE | P6/S11 | exit criteria Beta (08-qa) |
| IMP-QA-007 | UAT với 5 studio (cưới/kỷ yếu/viện ảnh) kịch bản thật | 006 | 4 | PM+BA | P7/S12 | biên bản |
| IMP-QA-008 | Kiểm thử bảo mật (CSP, tamper sig, tamper license, path traversal, pentest nhẹ) | SEC-001..003 | 4 | QA | P7/S12 | báo cáo; 0 critical/high |

## 18. TREND / DOC — Nội dung trend & tài liệu (tham chiếu)
| ID | Task | Dep | d | Role | Ph/Sp | DoD |
|---|---|---|---|---|---|---|
| IMP-TRD-001 | Preset pack 50 trend VN/CN/JP/KR/film (tham số + LUT gốc, tên song ngữ, ảnh thumb) | COL-007, IO-008 | 15 | TC+IMG | P4/S8 | review thẩm mỹ 3 photographer; skin test pass; legal OK |
| IMP-TRD-002 | Bộ ảnh mẫu bundle (có model release/CC0) cho onboarding & thumbnail preset | – | 4 | TC | P4/S8 | giấy phép rõ |
| IMP-DOC-001 | Duy trì bộ tài liệu (ADR, API, changelog) | – | 6 | TL+PM | liên tục | review mỗi sprint |

## 19. Tổng hợp & phụ thuộc quan trọng
```mermaid
flowchart LR
  FND --> RAW --> GPU --> PIPE --> UI
  PIPE --> MSK --> RET
  AI --> MSK
  AI --> RET
  COL --> GPU
  IO --> PRESET[IO-008/009] --> UI
  PIPE --> EXP --> PKG
  UI --> TIP --> GUIDE
  I18N --> TIP
  LIC --> PKG
  UPD --> PKG
  PKG --> RELEASE((1.0))
```
**Đường găng (critical path):** FND-001 → RAW-001 → RAW-002 → GPU-004 → GPU-005/007 → PIPE-005/006 → UI-003 → UI-006 → (Phase 2) GPU-009 → MSK → AI-006 → RET-001…008 → TRD-001 → PIPE-007 → EXP-001 → QA-005 → QA-006 → PKG-004.
**Quy tắc buffer:** +20% ngày (rủi ro GPU/AI) cộng vào kế hoạch thực; mỗi sprint dành 15% cho bug/tech-debt.
**Cổng chất lượng (phase gate):** P1: mở RAW + edit cơ bản đạt perf NFR; P2: mask + export tile 24MP; P3: retouch guardrail pass; P4: preset pack duyệt; P5: i18n 100%, guide ≥ 60 trang, tooltip 100% tool; P6: beta exit; P7: ký + cài sạch.

## 20. Tổng ước lượng & năng lực
| Module | Ngày-người | Module | Ngày-người |
|---|---|---|---|
| FND | 23.5 | RET | 73 |
| RAW | 27 | UI | 110 |
| GPU | 96 | I18N | 22 |
| COL | 42 | TIP | 30 |
| PIPE | 44 | GUIDE | 39 |
| IO | 40 | EXP | 18 |
| MSK | 31 | LIC+SEC+UPD | 32 |
| AI | 65 | PKG | 22 |
| QA | 51 | TRD+DOC | 25 |
| **Tổng** | **≈ 790 d** | | |

Năng lực: 7 vai trò × 120 ngày làm việc (24 tuần) ≈ 840 d thô; trừ họp/review/nghỉ (~15%) ≈ 715 d hiệu dụng. **Thiếu ~75 d (≈ 10%)** → phương án: (1) dời khỏi 1.0 các hạng mục đánh dấu v1.1/v2 (IMP-RET-012 body reshape 8 d, AI-013 worker 6 d, EXP-004 3 d, COL-009 3 d, UI-022 6 d, RAW-006 HEIF 3 d, IO-010 3 d = ~32 d); (2) thuê ngoài nội dung (tooltip/guide dịch, preset pack) ~25 d; (3) cắt phạm vi X-Trans Markesteijn-3 xuống 1-pass cho preview + 3-pass chỉ export nếu trễ. Các hạng mục đánh dấu được xem là "stretch" khi lập backlog sprint.
