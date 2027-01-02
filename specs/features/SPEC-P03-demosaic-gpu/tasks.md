---
id: TASKS-P03
spec: SPEC-P03
status: Draft
---
# Tasks — SPEC-P03 Demosaic GPU

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung (mọi task):** test viết **trước** (commit test đỏ trước commit cài đặt) và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; `unsafe` có `// SAFETY:`; WGSL qua naga validate (build.rs); không đọc/chép mã GPL/AGPL (RawTherapee, darktable, RCD gốc, RapidRAW) — PR có mục **"Nguồn tham khảo"** (chỉ spec này, bài báo, mô tả công khai); không cập nhật golden để ép xanh (Hiến chương 4.4); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

**Routing:** Opus = review hợp đồng/clean-room, task nhiều rủi ro số học; Sonnet = cài đặt; Haiku = dữ liệu test, bench boilerplate, i18n. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → 04 → 05`; `02 → 03`; `{02,04} → 06`; `{02,04} → 07 → 08`; `{05,08} → 09`; `{04} → 10 → 11`; `10 → 12 → 13 → 14`; `{11,14} → 09b`; `Q-P03-01 → 15 → 16`; `{09,16} → 17`; `{09,14,16} → 18 → 19`; `{09} → 20`; `— → 21`; `— → 22`; tất cả → 23. IMP: IMP-GPU-004, -005, -006, -007, -018 (phần demosaic), IMP-PIPE-006 (giao diện).

## T-P03-01 — Contracts: `DemosaicParams`/`AlgoParams` (bytemuck) + `resolve_algo` + `key_ext`
- **Refs:** REQ-P03-08, REQ-P03-09, `contracts/demosaic_types.rs`, `contracts/demosaic_uniforms.wgsl`
- **Depends:** SPEC-P02 T-P02-01 (params `Demosaic`), SPEC-F02/IMP-GPU-003 (PassBuilder + naga)
- **Files:** `crates/literaw-core/src/nodes/demosaic/mod.rs`, `crates/literaw-gpu/shaders/demosaic/common.wgsl`, tests
- **Mô tả:** struct `#[repr(C)]` + `Pod`; test so offset từ naga reflection = offset Rust; bảng `resolve_algo` đầy đủ.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust (Opus review layout)
- **Test trước:** TC-UNIT-DEMOS-004 (bảng resolve, gồm mismatch CFA + warn), TC-UNIT-DEMOS-007 (size_of = 496/32, offset khớp naga)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #47)

## T-P03-02 — Testkit: re-mosaic, chart tổng hợp, metric (CPSNR, false color, zipper, maze)
- **Refs:** AC-P03-03, AC-P03-04, plan §7
- **Depends:** SPEC-P02 T-P02-12 (golden harness)
- **Files:** `crates/literaw-testkit/src/{mosaic_synth,demosaic_metrics}.rs`, `tools/golden-gen/src/charts.rs`, tests
- **Mô tả:** sinh Siemens star / zone plate / cạnh nghiêng / xám + nhiễu Poisson-Gauss (seed cố định); re-mosaic Bayer 4 pha + X-Trans 2 pha từ RGB; metric theo định nghĩa plan §7.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** self-test metric: CPSNR(ảnh, chính nó) = ∞; false_color(xám thuần) = 0; maze_ratio(nhiễu trắng) ≈ 1 ± 0.2; zipper(ảnh có zipper tổng hợp) > 0.1
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #43)

## T-P03-03 — Bộ GT-24 + SYN-CHART vào testdata (git-lfs, sha256, license)
- **Refs:** `contracts/golden-manifest.json`, Q-P03-10
- **Depends:** T-P03-02
- **Files:** `testdata/demosaic/**`, `testdata/LICENSES.md` (mục mới), cập nhật sha256 trong manifest bản repo
- **Mô tả:** chọn 24 RAW CC0 (raw.pixls.us `data-unique`), xử lý → EXR tuyến tính downsample ×4; ghi nguồn từng ảnh. Không Kodak/McMaster.
- **Routing:** model=haiku · effort=low · agent=test-writer (QA duyệt danh sách ảnh)
- **Test trước:** test manifest: mọi file tồn tại, sha256 khớp, license ∈ {CC0, project}
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P03-04 — N01 CPU + pad bảo toàn pha CFA + `TilePlan`
- **Refs:** REQ-P03-01, REQ-P03-10, REQ-P03-11, AC-P03-01, AC-P03-07
- **Depends:** T-P03-01, SPEC-P01 (`Cfa::shifted`)
- **Files:** `crates/literaw-core/src/nodes/demosaic/{normalize,pad,tile}.rs`, tests
- **Mô tả:** N01 CPU + pad bảo toàn pha CFA + `TilePlan`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-001 (công thức, ±1 ulp, v<black→0), TC-UNIT-PIPE-004 (proptest phủ kín/halo), TC-UNIT-DEMOS-003 (pad: `cfa(reflect(x)) == cfa(x)` mọi pha 2/6, ảnh ≥ 2P)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #56)

## T-P03-05 — N01 GPU: upload `R16Uint` + `n01_normalize.wgsl` + parity
- **Refs:** REQ-P03-01, REQ-P03-13, AC-P03-01, IMP-GPU-004
- **Depends:** T-P03-04, SPEC-F02/IMP-GPU-001..003
- **Files:** `crates/literaw-gpu/shaders/demosaic/n01_normalize.wgsl`, `crates/literaw-gpu/src/nodes/demosaic.rs` (phần N01), tests
- **Mô tả:** N01 GPU: upload `R16Uint` + `n01_normalize.wgsl` + parity.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-001 (GPU = CPU ±1 ulp trên WARP/llvmpipe CI), TC-PERF-DEMOS-001 (khung bench upload + N01)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #202)

## T-P03-06 — Half-size superpixel CPU + GPU (Bayer 2×2, X-Trans 3×3)
- **Refs:** REQ-P03-06, AC-P03-09
- **Depends:** T-P03-02, T-P03-04, T-P03-05
- **Files:** `crates/literaw-core/src/nodes/demosaic/halfsize.rs`, `crates/literaw-gpu/shaders/demosaic/halfsize.wgsl`, tests
- **Mô tả:** Half-size superpixel CPU + GPU (Bayer 2×2, X-Trans 3×3).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-008 (X-Trans: chọn pha 3×3 có đúng 5G/2R/2B cho mọi pattern X-Trans hợp lệ; sai pattern → Err), TC-INT-PIPE-010 (half-size vs RCD downscale — bật khi T-P03-08 xong)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #227)

## T-P03-07 — RCD CPU reference (clean-room) + hiệu chỉnh hằng số + **đóng băng ngưỡng CPSNR**
- **Refs:** REQ-P03-03, REQ-P03-07, AC-P03-03, AC-P03-04, plan §3.2, Q-P03-02, Q-P03-11
- **Depends:** T-P03-02, T-P03-03, T-P03-04
- **Files:** `crates/literaw-core/src/nodes/demosaic/rcd.rs`, `crates/literaw-golden/tests/demosaic_gt.rs`, `specs/.../verification.md` (bảng hiệu chỉnh)
- **Mô tả:** cài đặt chỉ từ plan §3.2; đo CPSNR GT-24, artefact chart; ghi kết quả + đề xuất ngưỡng cuối (Imaging duyệt) — **không** sửa spec, ghi vào verification + câu hỏi mở nếu ngưỡng tạm không đạt. Đo black bias của kẹp âm (Q-P03-11).
- **Routing:** model=opus · effort=high · agent=implementer-rust (số học tinh tế; clean-room)
- **Test trước:** TC-GOLD-DEMOS-001 (RCD), TC-GOLD-DEMOS-003 (RCD), TC-INT-PIPE-019 (CPU: 0 NaN)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #252) — đo trên proxy tổng hợp; còn mở (`verification.md` §6): hiệu chỉnh GT-24 + đóng băng ngưỡng CPSNR chờ T-P03-03, false color RCD trên Siemens star/zone plate > 2.0

## T-P03-08 — RCD GPU (6 pass) + parity + tile bit-identical
- **Refs:** REQ-P03-03, REQ-P03-07, REQ-P03-11, REQ-P03-13, AC-P03-05, AC-P03-06, AC-P03-07, IMP-GPU-005
- **Depends:** T-P03-05, T-P03-07
- **Files:** `crates/literaw-gpu/shaders/demosaic/rcd.wgsl`, `crates/literaw-gpu/src/nodes/demosaic.rs` (RCD), tests
- **Mô tả:** RCD GPU (6 pass) + parity + tile bit-identical.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-001 (RCD), TC-INT-PIPE-012, TC-INT-PIPE-019, TC-UNIT-DEMOS-003 (tile lõi bit-identical GPU)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #256)

## T-P03-09 — `finalize` (gỡ wb_ref, clip bitmask A) + hook giai đoạn H + `DemosaicNode` NodeExec (auto, span, cancel, OOM)
- **Refs:** REQ-P03-02, REQ-P03-08, REQ-P03-14, REQ-P03-15, REQ-P03-16, REQ-P03-17, AC-P03-02, AC-P03-08, AC-P03-11, AC-P03-12
- **Depends:** T-P03-06, T-P03-08, SPEC-P02 T-P02-10/-11 (NodeExec, scheduler)
- **Files:** `crates/literaw-core/src/nodes/demosaic/mod.rs`, `crates/literaw-gpu/shaders/demosaic/finalize.wgsl`, `crates/literaw-gpu/src/nodes/demosaic.rs`, tests
- **Mô tả:** hook H cuối N04 (sau demosaic, trước finalize) gọi trait `HighlightStage` (SPEC-P05 hiện thực; mặc định no-op cho tới T-P05-xx); key ext thêm `hl_mode` + `HighlightStage.impl_version` (0 khi off), halo thêm halo H (REQ-P02-33…37, CHG-003; liên kết T-P02-21).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-002, TC-UNIT-DEMOS-004 (chuỗi algo qua span), TC-UNIT-DEMOS-005 (hủy ≤ 1 pass, VRAM về pool, OOM 1024→512→256→Oom), TC-UNIT-DEMOS-006, TC-INT-PIPE-015
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #264) — đường CPU; còn mở (`verification.md` AC-P03-08/-11): executor GPU của N04, VRAM pool, nối key ext vào `CpuExecutor`; test span ổn định khi chạy song song (PR #529)

## T-P03-09b — Nối M1/M3 vào `DemosaicNode` (X-Trans) + test chuỗi auto X-Trans
- **Refs:** REQ-P03-08, AC-P03-08
- **Depends:** T-P03-09, T-P03-11, T-P03-14
- **Files:** `crates/literaw-gpu/src/nodes/demosaic.rs`, tests
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-004 (nhánh X-Trans)
- **Trạng thái:** Done (PR #310)

## T-P03-10 — `xtrans_tables(cfa)` + Markesteijn-1 CPU reference
- **Refs:** REQ-P03-04, REQ-P03-18, plan §3.4, Q-P03-03
- **Depends:** T-P03-02, T-P03-04
- **Files:** `crates/literaw-core/src/nodes/demosaic/markesteijn.rs`, tests
- **Mô tả:** `xtrans_tables(cfa)` + Markesteijn-1 CPU reference.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-009 (bảng: mọi tap trỏ đúng màu kỳ vọng cho 36 pha; `same_color_step` đúng), TC-GOLD-DEMOS-002 (M1), TC-GOLD-DEMOS-003 (maze M1)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #86)

## T-P03-11 — Markesteijn-1 GPU + parity
- **Refs:** REQ-P03-04, REQ-P03-07, AC-P03-05, IMP-GPU-007
- **Depends:** T-P03-05, T-P03-10
- **Files:** `crates/literaw-gpu/shaders/demosaic/markesteijn.wgsl` (M1 entry), `crates/literaw-gpu/src/nodes/demosaic.rs`, tests
- **Mô tả:** kiểm `rgba16float` read_write storage trên adapter; fallback ping-pong write-only nếu thiếu feature.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-002 (M1), TC-INT-PIPE-019
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #213)

## T-P03-12 — False-color median CPU/GPU + Markesteijn-3 CPU reference (lượt 2–3, 8 giả thuyết)
- **Refs:** REQ-P03-04, REQ-P03-18, plan §3.4–3.5, Q-P03-06
- **Depends:** T-P03-10
- **Files:** `crates/literaw-core/src/nodes/demosaic/{markesteijn,falsecolor}.rs`, `crates/literaw-gpu/shaders/demosaic/falsecolor.wgsl`, tests
- **Mô tả:** False-color median CPU/GPU + Markesteijn-3 CPU reference (lượt 2–3, 8 giả thuyết).
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-010 (median mạng so sánh = median sắp xếp, proptest), TC-GOLD-DEMOS-002 (M3 ≥ M1 + 0.5 dB), TC-GOLD-DEMOS-003 (maze M3)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #97)

## T-P03-13 — Markesteijn-3 GPU (phần 1): giả thuyết 8 hướng + green refine 2 lượt
- **Refs:** REQ-P03-04, IMP-GPU-007
- **Depends:** T-P03-11, T-P03-12
- **Files:** `crates/literaw-gpu/shaders/demosaic/markesteijn.wgsl` (`mk_green_dirs`, `mk_rb_dirs`, `mk_green_refine`), tests
- **Mô tả:** Markesteijn-3 GPU (phần 1): giả thuyết 8 hướng + green refine 2 lượt.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** parity trung gian: buffer giả thuyết GPU vs CPU (max abs ≤ 1e-4) trên SYN-CHART 256²
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #220)

## T-P03-14 — Markesteijn-3 GPU (phần 2): đạo hàm, homogeneity, chọn hướng + parity + tile
- **Refs:** REQ-P03-04, REQ-P03-07, REQ-P03-11, AC-P03-05, AC-P03-07
- **Depends:** T-P03-13
- **Files:** `crates/literaw-gpu/shaders/demosaic/markesteijn.wgsl` (`mk_deriv`, `mk_homog`, `mk_select`), tests
- **Mô tả:** Markesteijn-3 GPU (phần 2): đạo hàm, homogeneity, chọn hướng + parity + tile.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review nếu parity cạnh > ngưỡng)
- **Test trước:** TC-INT-PIPE-002 (M3), TC-UNIT-DEMOS-003 (tile lõi M3), TC-INT-PIPE-009 (RAF 40MP)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #235)

## T-P03-15 — HQ-Bayer CPU reference (Menon 2007 mặc định) — **chặn bởi Q-P03-01**
- **Refs:** REQ-P03-05, plan §3.3
- **Depends:** T-P03-07, quyết định Q-P03-01 (Legal + Imaging)
- **Files:** `crates/literaw-core/src/nodes/demosaic/hq.rs`, `tools/oracle-colour-demosaicing/` (script Python BSD-3 chỉ chạy dev), tests
- **Mô tả:** HQ-Bayer CPU reference (Menon 2007 mặc định) — **chặn bởi Q-P03-01**.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** so oracle colour-demosaicing Menon2007 trên GT-24 (CPSNR chênh ≤ 0.2 dB — kiểm hiểu đúng bài báo), TC-GOLD-DEMOS-001 (HQ ≥ RCD + 0.3 dB), TC-GOLD-DEMOS-003 (HQ)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** In Progress (PR #311) — kernel CPU và nối N04 xong; còn mở (`verification.md` §6): chưa chạy oracle `colour-demosaicing`, HQ ≥ RCD + 0.3 dB chờ GT-24 (T-P03-03), false color HQ trên Siemens star/zone plate > 1.5

## T-P03-16 — HQ-Bayer GPU + parity + tile 768/1024
- **Refs:** REQ-P03-05, REQ-P03-07, REQ-P03-11, IMP-GPU-006
- **Depends:** T-P03-08, T-P03-15
- **Files:** `crates/literaw-gpu/shaders/demosaic/hq_menon.wgsl`, `crates/literaw-gpu/src/nodes/demosaic.rs`, tests
- **Mô tả:** HQ-Bayer GPU + parity + tile 768/1024.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-001 (HQ), TC-UNIT-DEMOS-003 (HQ tile)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #324)

## T-P03-17 — Đường ROI zoom 100% (viewport + halo, tile 512, thuật toán settled)
- **Refs:** REQ-P03-12, AC-P03-10, FR-029
- **Depends:** T-P03-09, T-P03-16, SPEC-P11 (tile cache L0) hoặc stub
- **Files:** `crates/literaw-gpu/src/nodes/demosaic.rs` (ROI), `crates/literaw-app/tests/zoom100.rs`
- **Mô tả:** Đường ROI zoom 100% (viewport + halo, tile 512, thuật toán settled).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-DEMOS-002 (tile đầu ≤ 200 ms e2e Tier B; CI chỉ đo GPU time trên WARP như smoke)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #474) — tile GPU + smoke; còn mở (`verification.md` AC-P03-10): đo e2e Tier B, nối cache L0 P11

## T-P03-18 — Benchmark Tier A/B/C + CPU ref + baseline hồi quy 10%
- **Refs:** spec §5, AC-P03-14, Hiến chương 3.3
- **Depends:** T-P03-09, T-P03-14, T-P03-16
- **Files:** `crates/literaw-gpu/benches/demosaic.rs`, `crates/literaw-core/benches/demosaic_cpu.rs`, `bench/baselines/demosaic.json`
- **Mô tả:** Benchmark Tier A/B/C + CPU ref + baseline hồi quy 10%.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-DEMOS-001, -003, -004 (khung + xuất JSON theo F02 `bench-result.schema.json`)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #341) — khung bench + JSON `target/bench/demosaic-{gpu,cpu}.json` + ngân sách Tier A/B/C trong `bench/baselines/demosaic.json`; chưa có số đo Tier B thật (baseline_ms = null) và gate 10% chưa nối CI; JSON không theo F02 schema (schema là contract preview-sink, không khớp).

## T-P03-19 — Golden G2 hồi quy + ma trận parity DX12/Vulkan/WARP trong CI (nightly)
- **Refs:** AC-P03-05, AC-P03-13, TC-GOLD-DEMOS-004
- **Depends:** T-P03-18
- **Files:** `crates/literaw-golden/tests/demosaic_g2.rs`, `.github/workflows/nightly.yml` (job golden-demosaic — chỉ thêm job)
- **Mô tả:** Golden G2 hồi quy + ma trận parity DX12/Vulkan/WARP trong CI (nightly).
- **Routing:** model=sonnet · effort=low · agent=test-writer
- **Test trước:** TC-GOLD-DEMOS-004, TC-INT-PIPE-016, TC-INT-PIPE-017
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #789) — ma trận nightly `llvmpipe`, `warp` và `dx12-vulkan` (RTX 5070 Ti) đã chạy xanh trên mosaic tổng hợp; bộ 30 RAW G2 và golden theo lớp adapter được Imaging duyệt chưa có trong `testdata/`

## T-P03-20 — Công cụ oracle LibRaw (dev-only, báo cáo, không gate)
- **Refs:** Q-P03-03, Q-P03-08
- **Depends:** T-P03-09, SPEC-F01 (literaw-raw-sys)
- **Files:** `tools/libraw-oracle/**`
- **Mô tả:** chạy `dcraw_process` (AHD, X-Trans 3-pass) trên G2 → PSNR/ΔE so với kết quả LiteRAW → báo cáo HTML; **không** liên kết vào binary phát hành (cargo-deny/`cargo tree` kiểm).
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** test `cargo tree -p literaw-app` không chứa `libraw-oracle`
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #487)

## T-P03-21 — i18n `edit.detail.demosaic_method` (+ option) vi/en + mục guide
- **Refs:** spec §6, Hiến chương 5.1, 6.1
- **Depends:** SPEC-F05 T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/03-chinh-sua-co-ban.md` (mục demosaic), `.../en/...`
- **Mô tả:** i18n `edit.detail.demosaic_method` (+ option) vi/en + mục guide.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (Content duyệt)
- **Test trước:** TC-UNIT-PARAM-002 (key tồn tại đủ 4 trường), `pnpm i18n:check`
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #28)

## T-P03-22 — CHG đề xuất: HL ở N04, enum `amaze`→`hq`, P01 LinearRaw
- **Refs:** Q-P03-01, Q-P03-04, Q-P03-05
- **Depends:** — (song song, sau khi Q được thảo luận)
- **Files:** `specs/changes/CHG-<n>-demosaic-p02-p01-adjust.md`
- **Mô tả:** CHG đề xuất: HL ở N04, enum `amaze`→`hq`, P01 LinearRaw. **Cập nhật:** phần HL ở N04 đã được CHG-003 phê duyệt và áp; còn lại `amaze`→`hq` (Q-P03-01) và P01 LinearRaw (Q-P03-04).
- **Routing:** model=opus · effort=medium · agent=spec-writer
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-P03-23 — Verification + RTM
- **Refs:** mọi AC-P03-*
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-P03-demosaic-gpu/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Verification + RTM.
- **Routing:** model=sonnet · effort=low · agent=reviewer
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian

## T-P03-24 — Bỏ giả định đầu vào đã khử nhiễu trong demosaic (CHG-005)
- **Refs:** REQ-P03-06, REQ-P02-38 (CHG-005)
- **Depends:** T-P03-09
- **Files:** `crates/literaw-core/src/nodes/demosaic/mod.rs`, `specs/features/SPEC-P03-demosaic-gpu/plan.md`, tests
- **Mô tả:** N04 không còn nhận đầu vào đã khử nhiễu (denoise → N04N sau N04); ước lượng nhiễu cho demosaic (nếu có) dùng tham số thô; key N04 dùng key(N02) thay key(N03); `Interactive` half-size khi N01–N02 đổi. (T-P03-CHG5-01)
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-004 (chuỗi algo qua span, không phụ thuộc N03), TC-INT-PIPE-022 (đổi `denoise.*` → N04 hit)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-DEMOS-001…010, TC-GOLD-DEMOS-001…004, TC-PERF-DEMOS-001…004 (module mới `DEMOS`).

## T-P03-25 — Dùng demosaic và giai đoạn H đã chọn ở khung settled
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P03-08, REQ-P05-09, contracts/demosaic_types.rs
- **Depends:** T-P10-20, T-P09-15, T-P03-09, T-P03-09b, T-P05-08, T-P05-09
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/demosaic/mod.rs,pyramid/build.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Giữ half-size cho khung mở nhanh. Dùng chung cách tạo seed N04 cho khung settled và export, qua DemosaicNode và hook H đã có, chính sách thuật toán/level của P03 và prep opposed toàn ảnh dùng lại theo khóa. Đổi demosaic.method hoặc hl_reconstruct làm mới seed và các prep phụ thuộc; tôn trọng giới hạn pyramid/memory/cancel.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DEMOS-004, TC-GOLD-TONE-002 và TC-INT-PIPE-010 qua executor preview + export. RAW Bayer/X-Trans với chi tiết màu và vùng clip; kiểm lựa chọn thuộc CFA tương ứng và off/clip/opposed. Khung settled cho thấy từng chỉnh sửa, đạt ngưỡng gốc và khớp export thu nhỏ sau đổi tham số.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #715)
