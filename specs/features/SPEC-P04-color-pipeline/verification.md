---
id: VER-P04
spec: SPEC-P04
status: Draft
date: 2026-12-19
---
# Báo cáo kiểm chứng — SPEC-P04

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-P04-01 | REQ-P04-02, -03 | TC-UNIT-COLOR-004, -005, -006 | Đạt (`cargo test -p literaw-color`, T-P04-01) | PR #18; `crates/literaw-color/src/{primaries,cat}.rs` (25 unit + 1 doc test xanh) |
| AC-P04-02 | REQ-P04-04, -05 | TC-UNIT-COLOR-015, -016 | Đạt (`cargo test -p literaw-color`, T-P04-03) | `crates/literaw-color/src/dng.rs` |
| AC-P04-03 | REQ-P04-06, -07 | TC-UNIT-COLOR-017 | Đạt (`cargo test -p literaw-color`, T-P04-03) | `crates/literaw-color/src/dng.rs` |
| AC-P04-04 | REQ-P04-08 | TC-UNIT-COLOR-018 | Đạt (`cargo test -p literaw-color`, T-P04-04; CHG-011); V-01 chờ Imaging | PR #40; `crates/literaw-color/src/gamut.rs` |
| AC-P04-05 | REQ-P04-09..11 | TC-UNIT-COLOR-019, TC-GOLD-COLOR-003, TC-INT-COLOR-002 | Một phần: TC-UNIT-COLOR-019 đạt (`cargo test -p literaw-color -p dcp-gen`, T-P04-11); TC-GOLD-COLOR-003 đạt (T-P04-12): MT-1 ΔE00 max ≤ 0.0004 trên 7 cấu hình (432 điểm; HSM 1/2 illuminant, Look, encoding 0/1, I = 50/100/200); hue quấn 359° → 0° liên tục; I = 0 đúng bit (CPU và GPU); TC-INT-COLOR-002 đạt (`cargo test -p literaw-app --test profiles_ipc`, T-P04-15): import → `dcp:<blake3>` và chép vào thư mục profiles; DCP hỏng → `E_INVALID_ARG`; preset export của profile policy 2 chỉ chứa id. Chưa nối UI | `crates/literaw-color/src/dcp.rs`, `tools/dcp-gen/`, `fuzz/fuzz_targets/dcp_parse.rs` (6 DCP-SYN hợp lệ, 5 tệp hỏng, 2×10 000 mẫu fuzz đột biến 0 crash); PR #312; `tools/dcp-ref/dcp_ref.py`, `tools/dcp-gen/tests/dcp_ref.rs` |
| AC-P04-06 | REQ-P04-12, -13 | TC-GOLD-COLOR-004, TC-UNIT-COLOR-009, -020 | Một phần: TC-GOLD-COLOR-004 đạt cho LUT 65³ vs moxcms (mean ≤ 0.059, max ≤ 0.60; gate 0.1 / 0.65, CHG-0040) và moxcms vs lcms2 với 4 profile matrix/TRC (max ≤ 0.12); mục mở: profile mBA tổng hợp moxcms vs lcms2 max 1.47, chỉ báo cáo. T-P04-10: -009 đạt (4 đích, lệch hue ≤ 0.15°); -020 phần chia đôi 8 vòng đạt (≤ 0.31·C_b/256), phần knee ≤ ΔE00 0.3 đạt với k = 0.99 (CHG-0041; lưới 17³ trong gamut đích, max sRGB 0.099 / P3 0.204 / AdobeRGB 0.103 / Rec.2020 0.251); giải tích vs LUT ICC đạt trên cùng lưới, gồm mặt biên (mean ≤ 0.056, max ≤ 0.589). Chưa đánh giá chuyển sắc bão hòa bằng mắt (§6) | PR #281; `crates/literaw-color/tests/icc.rs`; PR #317; `crates/literaw-color/src/gamut.rs`, `crates/literaw-core/tests/output.rs` |
| AC-P04-07 | REQ-P04-12 | TC-UNIT-COLOR-007, -008, -021 | Đạt: -007, -008 (T-P04-01); -021 (T-P04-10: đủ 256 mức, lệch < 1 LSB, hai lần chạy cùng bit, tile = full trên CPU và GPU). Ramp 16-bit tuyến tính cho sRGB/P3; AdobeRGB và Rec.2020 dùng ramp 16-bit đều trong miền mã hóa, vì gamma thuần nhảy 1.6–2.5 mức 8-bit ngay ở bước tuyến tính đầu tiên | PR #18; `crates/literaw-color/src/transfer.rs`; PR #317; `crates/literaw-core/tests/output.rs`, `crates/literaw-gpu/tests/output.rs` |
| AC-P04-08 | REQ-P04-14 | TC-INT-COLOR-003 (thủ công) | Một phần: unit chọn target theo caps, đổi ICC màn hình → `display_profile` và key N18 đổi đạt (`cargo test -p literaw-app --test display_target`, T-P04-16). TC-INT-COLOR-003 (colorimeter) chưa chạy; đọc ICC trên Windows mới được type-check (`x86_64-pc-windows-msvc`), chưa chạy trên máy thật; chưa nối vào PreviewSink/đồ thị preview | `crates/literaw-app/src/display/`, `crates/literaw-app/tests/display_target.rs` |
| AC-P04-09 | REQ-P04-15 | TC-INT-PIPE-018, TC-GOLD-COLOR-005 | TC-INT-PIPE-018 đạt trên TIFF ProPhoto 16-bit và PNG Display P3 tổng hợp: ICC đích khớp từng byte khi xuất sRGB/P3, lệch hue da Oklab tối đa 0.020394°. TC-GOLD-COLOR-005 đạt trên mẫu RGB 8-bit tổng hợp, tắt dither: ΔE00 max 0.069533 (sRGB), 0.112015 (Display P3). Chưa chạy bộ G6 gốc vì chưa có trong repo. | `cargo test -p literaw-core --test rgb_input -- --nocapture`; `cargo test -p literaw-io --test encode_tiff_png -- --nocapture` |
| AC-P04-10 | REQ-P04-16 | TC-UNIT-COLOR-010, -011, -022 | -010, -011 (MT-0), -012, -022 (Oklab + MT-1 L* 49.5 ± 1.5, MT-1cam, stats self-test) đạt (`cargo test -p literaw-color`, T-P04-05/06) | PR #46 (T-P04-05); `crates/literaw-color/src/measure.rs` (T-P04-06) |
| AC-P04-11 | REQ-P04-17, -19 | TC-INT-COLOR-001, TC-INT-PIPE-003, TC-UNIT-COLOR-012, TC-INT-PIPE-019, TC-GOLD-COLOR-006, TC-INT-PIPE-016 | Một phần. T-P04-10: N18 GPU vs CPU, 14 200 px (17³ ở 2 mức sáng, ramp xám, stress), adapter `llvmpipe`, ΔE00 trên màu đích đã giải mã: 4 đích giải tích max ≤ 0.0002, LUT ICC mean 0.010 / max 0.075; 0 NaN/Inf. T-P04-07: N05+N06 GPU vs CPU trên G1-RAMP tổng hợp (17³, ramp xám, stress âm/2¹⁶/laser; 9 300 px, 3 bộ tham số), adapter `llvmpipe`: MT-1 mean ≤ 0.0074, p95 ≤ 0.0142, max ≤ 0.0381; 0 NaN/Inf ở CPU và GPU. Nhánh `HAS_DCP` (T-P04-12; 10 bộ tham số DCP, cùng 9 300 px, `llvmpipe`): mean ≤ 0.0068, p95 ≤ 0.0137, max ≤ 0.0465. T-P04-18 (`crates/literaw-testkit/tests/color_g2.rs`): TC-GOLD-COLOR-006 đạt trên G2 tổng hợp (3 mô hình camera DNG 2-illuminant FM/CM + LibRaw; `R00_neutral` xác định bit-identical, SSIM 1.000, khớp baseline ≤ 0.05/0.15; `R10_export_sizes` P3 LUT 65³ vs giải tích trong gamut mean ≤ 0.0129, p95 ≤ 0.0440, SSIM 1.000) và G6 tổng hợp (sRGB/Display P3 round-trip mean ≤ 0.0047, p95 ≤ 0.0089, SSIM 1.000; ProPhoto→sRGB khớp baseline); TC-INT-COLOR-001 toàn chuỗi N05+N06(±DCP)→N18 trên `llvmpipe` (Software, hệ số 2.0): worst mean `0.0190`, p95 `0.0498`, max `0.1050`, 0 NaN/Inf; TC-INT-PIPE-016 (DX12 vs Vulkan, ngưỡng mean ≤ 0.3) và job nightly `color-parity-software` (Vulkan/llvmpipe + DX12/WARP) + `color-parity-dgpu` (self-hosted GPU) đã thêm vào `.github/workflows/nightly.yml`. Chưa chạy trên máy thật: bộ ảnh G2/G6 có bản quyền, adapter dgpu, DX12 vs Vulkan cùng máy, TC-INT-PIPE-003 | `crates/literaw-gpu/tests/color_base.rs`, `crates/literaw-core/tests/color_base.rs`; PR #317; `crates/literaw-gpu/tests/output.rs`; `crates/literaw-testkit/tests/color_g2.rs`, `.github/workflows/nightly.yml` |
| AC-P04-12 | REQ-P04-18 | TC-GOLD-COLOR-001, -002 | Một phần: TC-GOLD-COLOR-001 đạt (`cargo test -p literaw-testkit --test colorchecker`, T-P04-17): SYN-CC (D65 & StdA, CM & FM, chuỗi N04 HQ → WB ô 20–23 → N05+N06 → MT-0) Luther ΔE00 max `0.0040` (≤ 0.5), phi-Luther Gauss mean `0.412–0.571` (≤ 3.0); TC-GOLD-COLOR-002 chạy `report_only` (chờ CC-RAW + `vn_neutral` v1, IMP-COL-006) | `tools/cc-synth/`, `testdata/color/syn-cc/`, `crates/literaw-testkit/tests/colorchecker.rs` |
| AC-P04-13 | REQ-P04-20 | TC-PERF-COLOR-002 | Chưa chạy | |
| AC-P04-14 | §5 | TC-PERF-COLOR-001, -003 | Chưa chạy | |
| AC-P04-15 | REQ-P04-21 | TC-UNIT-COLOR-023 | Đạt (`cargo test -p literaw-color --test icc`, đọc bằng lcms2 + moxcms) | PR #281; `crates/literaw-color/src/icc.rs` |
| (contract) | REQ-P04-05, uniform | TC-UNIT-COLOR-024, -025 | Đạt: -025 (`cargo test -p literaw-color`, T-P04-02); -024 (`cargo test -p literaw-core --test color_base`, T-P04-07: 224 B, 14 offset khớp naga) | PR #31; `crates/literaw-color/src/cct.rs`; `crates/literaw-core/tests/color_base.rs` |

## 2. Ngân sách
| Chỉ số | Mục tiêu (A / B / C) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N05+N06 @L2 | 0.2 / 0.4 / 1.5 ms | | | |
| N05+N06 @L0 24MP | 1.5 / 4 / 15 ms | | | |
| + DCP @L2 / @L0 | 0.4/4 · 1/10 · 3/40 ms | | | |
| N18 @L2 | 0.5 / 1.5 / 5 ms | | | |
| N18 @L0 24MP | 3 / 8 / 30 ms | | | |
| Bake LUT 65³ | ≤ 150 ms | 5.44 ms (criterion `icc_bake`, Display P3) | WSL2 dev | Đạt |
| Đổi profile → frame | ≤ 100 ms (B) | | | |

## 3. Golden/Ảnh
- Báo cáo spike moxcms (T-P04-08, `spikes/moxcms-eval`, `moxcms 0.9.3` vs `lcms2 6.3.0`):
  - **License (BOM / Hiến chương 8.1):** `moxcms 0.9.3` = `BSD-3-Clause OR Apache-2.0` (phụ thuộc truyền tiếp: `pxfm 0.2.2` `BSD-3-Clause OR Apache-2.0`, `num-traits 0.2.19` `MIT OR Apache-2.0`), đạt `cargo deny check licenses bans sources` với `deny.toml`; chưa thêm vào crate sản phẩm (chỉ trong `spikes/moxcms-eval`). `lcms2 6.3.0` (`MIT`) chỉ dùng đối chiếu.
  - **Năng lực ghi ICC:** Ghi ICC **v4.4** (~648–676 B) hợp lệ cho cả 4 không gian xuất (`LiteRAW sRGB`, `LiteRAW Display P3`, `LiteRAW AdobeRGB-compatible (1998)`, `LiteRAW Rec.2020 (gamma 2.4)`), `lcms2` đọc hợp lệ (`is_matrix_shaper = true`), sai số colorant `≤ 7.6e-6` (ngưỡng `≤ 1e-4`), mô tả/bản quyền trung tính. **Giới hạn:** `moxcms 0.9.3` **không ghi ICC v2** (`writer.rs` tự nâng `< V4_0` lên `V4_0`), nhưng **đọc ICC v2** tốt (đã kiểm trên `lcms2` v2.4 sRGB: mean ΔE00 `0.0032`, max `0.0541`).
  - **LUT profile (`mAB `/`mBA `):** Đọc và biến đổi 2 chiều tốt trên profile màn hình LUT v4 tổng hợp 17³ (`A2B1 = mAB `, `B2A1 = mBA `, `lcms2.is_clut = true`), dùng `features = ["options"]`, `prefer_fixed_point: false`, `InterpolationMethod::Tetrahedral`, `BarycentricWeightScale::High`.
  - **Độ chính xác ΔE2000 vs `lcms2` (lưới 17³ = 4 913 điểm, f32, RelativeColorimetric, BPC tắt):** Matrix/TRC (sRGB v4/v2.4, Display P3, AdobeRGB-compat, Rec.2020 γ2.4, cả 2 chiều) mean `0.0026–0.0032`, p95 `≤ 0.0080`, max `≤ 0.0569`; LUT monitor `mBA`/`mAB` mean `0.0022–0.0025`, p95 `≤ 0.0065`, max `≤ 0.0579` — tất cả đạt ngưỡng REQ-P04-13 / AC-P04-06 (`mean ≤ 0.1`, `max ≤ 0.5`). Thời gian bake LUT f32 CPU (release): 33³ `0.84–1.89 ms` (ngân sách `≤ 30 ms`), 65³ `3.10–4.15 ms` (ngân sách `≤ 150 ms`).
  - **Quyết định Q-P04-05:** **Đạt — giữ phương án mặc định ship `moxcms 0.9.3`** cho T-P04-09 (bật feature `options`, `Tetrahedral` + `BarycentricWeightScale::High`, xuất ICC v4.4; không cần fallback `lcms2` runtime hay `tools/icc-gen` trừ khi cần xuất ICC v2 cũ).
- ColorChecker SYN-CC: Luther max `0.0040` (≤ 0.5) · phi-Luther mean `0.5705` (≤ 3.0) — D65 & StdA, CM & FM (`tools/cc-synth`, T-P04-17)
- ColorChecker CC-RAW (`vn_neutral` v1 / `camera_matrix` báo cáo): khung `report_only` sẵn sàng (`TC-GOLD-COLOR-002`); ô da 1–2 trên SYN-CC: hue Lab `42.8°–46.7°`, C* `24.0–33.3`; chờ ảnh CC-RAW + `vn_neutral` v1 (`IMP-COL-006`)
- WebView2 color management (Q-P04-07, colorimeter): ___
- Golden mới + người duyệt (Imaging): ___
- [ ] **V-01 (CHG-011, người thực hiện — đang chờ):** Imaging duyệt trên ảnh thật: màu bão hòa sau gamut compression không sáng gắt

## 4. i18n / Tooltip / Guide / A11y
- [x] `edit.profile.intensity`, `edit.profile.import_dcp`, `edit.profile.name.*`, `common.error.profile_invalid|icc_invalid` vi/en (T-P04-19)  - [x] guide `#profile-va-lut` (T-P04-19)  - [ ] bàn phím

## 5. Hiến chương
- [ ] 4.1–4.4  - [ ] 8.1 (không DCP/ICC bên thứ ba trong installer — license-gate)  - [ ] 9.3 (tên trung tính)  - [x] 12.2 (fuzz DCP — `fuzz/fuzz_targets/dcp_parse.rs`, T-P04-11)

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P04-01…12 đã chốt 2026-12-17; đề xuất đồng bộ tài liệu & ngưỡng được ghi tại `specs/changes/CHG-012-color-pipeline-alignment.md` (status: `Draft`, T-P04-21 — chờ PM/Tech Lead/Imaging/QA/Legal duyệt; lưu ý `02_IMAGE_PIPELINE`, `03_COLOR_SCIENCE` §1, `SPEC-P02` `camera_matrix`, `SPEC-P01` `REQ-P01-21` `DngColor` đã cập nhật trước đó, còn lại NFR-035/AC-MVP-N09/FR-045/03_COLOR §2.2–§2.3 và danh mục TC QA).
- Tiến độ task SPEC-P04 tại thời điểm lập báo cáo (2026-12-19): đã hoàn tất T-P04-01 (PR #18), T-P04-02 (PR #31), T-P04-04 (PR #40), T-P04-05 (PR #46), T-P04-08 (PR #32, spike `moxcms 0.9.3` đạt — giữ mặc định), T-P04-19 (PR #29, i18n/guide); các task còn lại (T-P04-03, 06, 07, 09–18, 20) đang `Todo` → các hàng AC/ngân sách tương ứng giữ trạng thái `Chưa chạy` và sẽ được cập nhật khi từng task hoàn tất.
- T-P04-07 còn mở: (a) `ColorBaseSource::camera_model_hash` (key ext N06, REQ-P04-22) đã có nhưng `CpuExecutor` chưa nhận key ext (giống N04, SPEC-P03 AC-P03-08); (b) `run_gpu` của N05/N06 chờ executor GPU, kernel hiện gọi qua `literaw_gpu::nodes::color_base::ColorBase`; (c) đầu vào và đầu ra N05+N06 kẹp ở ±65504 (trị lớn nhất của RGBA16F) để 2¹⁶ không thành Inf (REQ-P04-19); (d) `contracts/color_types.rs` ghi trường cuối của uniform là `_pad`, còn `contracts/color_uniforms.wgsl` ghi `exposure_gain` (cùng offset 220): code theo WGSL.
- T-P04-12 còn mở: (a) **chưa nối vào node N06**: `ColorBaseSource::resolve`, `color_base_px` và `camera_model_hash` (`crates/literaw-core/src/nodes/color_base.rs`, ngoài `Files` của task) chưa nhận `DcpTables`, nên chọn `dcp:<hash>` chưa đổi ảnh và key N06 chưa gồm bảng DCP (REQ-P04-09, -22); chưa task nào ghi phần này. (b) **Câu hỏi mở (Imaging):** với Encoding = 1, plan §3.5 nhân `Vscale` vào V tuyến tính; DNG Spec có thể yêu cầu nhân vào V đã mã hóa sRGB rồi giải mã (chưa đối chiếu được văn bản gốc). Code và `dcp-ref` đều theo plan §3.5, nên TC-GOLD-COLOR-003 không phát hiện được sai khác này. (c) `dcp-gen::synth_table` sinh Vscale ≠ 1 ở S = 0 khi có nhiều mức V (DNG Spec yêu cầu 1), làm ô xám phụ thuộc hue không xác định; `dcp_ref.py` bỏ ô xám của 2 tệp đó, ô xám được kiểm ở `hsm_90x30x1` và ở test GPU. (d) Chưa đo hiệu năng DCP (T-P04-20) và adapter dgpu.
- Mục kiểm chứng thủ công/bên ngoài còn chờ: V-01 (Imaging duyệt gamut compression CHG-011 trên ảnh thật); đo colorimeter WebView2 trong spike F02 (Q-P04-07); bộ CC-RAW + `vn_neutral` v1 (`IMP-COL-006`); Legal xác nhận tên "AdobeRGB-compatible (1998)" và dữ liệu phổ X-Rite/BabelColor cho test nội bộ (Q-P04-08, Q-P04-12).
- CHG-0041 (k = 0.99): **chưa đánh giá bằng mắt** chuyển sắc rất bão hòa. Màu ngoài gamut dồn vào 1% chroma cuối nên có thể bệt hơn k = 0.9; các test số ở AC-P04-06 không đo điều này. Chờ Imaging xem trên ảnh thật.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
