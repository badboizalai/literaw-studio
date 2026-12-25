---
id: CHG-0064
title: "SPEC-P06 — đồng bộ sanitize trong curve_uniforms.wgsl và đăng ký 13 TC mới vào docs/08-qa"
spec: SPEC-P06
status: Approved
owner: Imaging Lead
---
# CHG-0064 — Đồng bộ `sanitize` trong `curve_uniforms.wgsl` và đăng ký danh mục TC SPEC-P06 vào `docs/08-qa/`

## 1. Bối cảnh & trạng thái Q-P06-03
- **Q-P06-03 (SPEC-P02 `params.schema.json` — 5 key `edit.curve.param_*`):** Đã được áp dụng hoàn tất qua `CHG-0023` (PR #111, `specs/changes/CHG-0023-f04-p02-followups.md`, `status: Approved`) trên `crates/literaw-core/src/params/mod.rs`, `specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json` và `locales/{vi,en}.json`; 2 key còn lại (`edit.curve.monotone_lock`, `edit.curve.reset_channel`) và mục guide `#duong-cong` đã hoàn tất ở T-P06-13 (PR #320). Không mở CHG trùng lặp cho SPEC-P02.
- **Hai hạng mục còn lại của T-P06-15:**
  1. Lệch contract `fn sanitize` trong `SPEC-P06/contracts/curve_uniforms.wgsl` so với mã thực tế `crates/literaw-gpu/shaders/color/curve.wgsl` (ghi nhận tại T-P06-07, `verification.md` §6).
  2. Đăng ký 13 TC mới của SPEC-P06 vào `docs/08-qa/` (theo mẫu `CHG-013` của SPEC-P05).

## 2. Đề xuất thay đổi

### 2.1. `specs/features/SPEC-P06-tone-curve/contracts/curve_uniforms.wgsl` (MODIFIED)
Đổi thân `fn sanitize(x: vec3<f32>) -> vec3<f32>` từ so sánh `(x != x) | (abs(x) > vec3<f32>(3.0e38))` sang kiểm tra bit số mũ IEEE-754 để khớp `crates/literaw-gpu/shaders/color/curve.wgsl` (tránh việc trình dịch shader tối ưu bỏ `x != x`):
```wgsl
fn sanitize(x: vec3<f32>) -> vec3<f32> {
  let exp_bits = vec3<u32>(0x7f800000u);
  return select(x, vec3<f32>(0.0), (bitcast<vec3<u32>>(x) & exp_bits) == exp_bits);
}
```
Hành vi REQ-P06-14 (NaN/±Inf → 0) không đổi; không đổi bố cục uniform hay kết quả pixel hữu hạn.

### 2.2. Đăng ký 13 TC mới vào `docs/08-qa/` (ADDED)
TC dùng lại không đổi: `TC-UNIT-CURVE-001…007`, `TC-INT-PIPE-004`, `TC-INT-PIPE-019`.

#### `docs/08-qa/02_UNIT_TEST_PLAN.md` — thêm mục `5d. Danh mục TC SPEC-P06`
| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-CRV-001 | Không gian đường cong Π / Π⁻¹ (`literaw-color::curvespace`): lưới 33³ log-spaced `[−2⁻⁴, 2¹⁶]` + ramp xám `2⁻¹⁶…2¹⁶`, `s > 1`, NaN/Inf, `perceptual_luma` / `perceptual_luma_inv` | sai số tương đối ≤ 1e-5 khi `max(M_in·x) ≤ 16`, ≤ 1e-4 phần còn lại (CHG-0026); xám 0,1845 ⇒ `q = 0,4667 ± 1e-4`; NaN/Inf hữu hạn | P | H | P06 (AC-P06-01) |
| TC-UNIT-CRV-002 | Validate `curve.*`: `max_items`, `single_point`, `strictly_increasing`, `Range`, `NonFinite`, `splits` không tăng; chấp nhận `y` giảm | `E_INVALID_ARG` + JSON Pointer đúng quy ước `ParamError`; `y` giảm hợp lệ | E | H | P06 (AC-P06-03) |
| TC-UNIT-CRV-003 | Parametric curve (proptest 10⁴ tổ hợp `a_r ∈ [−100, 100]` và splits hợp lệ) | `P(0)=0`, `P(1)=1`, tăng nghiêm ngặt trên lưới 4096; mọi `a=0` = identity; Shadows +100 ⇒ `P(0,125) = 0,175 ± 1e-4` | P | H | P06 (AC-P06-04) |
| TC-UNIT-CRV-004 | Fade `b = 0,20·lift_blacks/100` và hợp thành `L_c = C_c ∘ F ∘ C_rgb ∘ P`; preset `vn-kem-01` | `lift_blacks=25` ⇒ `L(0)=0,05`, `L(1)=1` (±1e-6); `vn-kem-01` không giảm, `L(0)=15/255` | E | H | P06 (AC-P06-05) |
| TC-UNIT-CRV-005 | `lerp_points` (Amount FR-119) tại `t = 0 / 0,5 / 1 / 2` | `t=0 ⇒ A`, `t=1 ⇒ B` (±1e-6), `t=2 ⇒ y ∈ [0,1]` không giảm; ≤ 16 điểm | E | M | P06 (AC-P06-09) |
| TC-UNIT-CRV-006 | IPC `curve_sample(curve)`: 4 mảng 257 phần tử khớp bake; curve lỗi ⇒ `E_INVALID_ARG` | sai số ≤ 1e-6 so với bake; lỗi validate trả `E_INVALID_ARG` | E | H | P06 (AC-P06-10) |
| TC-UNIT-CRV-007 | Uniform layout `CurveParamsGpu` (32 B) khớp `curve.wgsl` qua naga reflect; `is_identity(default) = true` | `size_of = 32`, offset khớp naga | E | H | P06 (contract) |

#### `docs/08-qa/03_INTEGRATION_TEST_PLAN.md` — thêm mục `11. Danh mục TC SPEC-P06`
- `TC-INT-CRV-001`: N09 trung tính bị bỏ qua (`skipped`, key output = key input, Mega-Pass tắt `HAS_CURVE` giữ nguyên bit); cache key theo nội dung LUT (`A→B→A` trúng cache; đổi `splits` khi `parametric = 0` giữ nguyên khóa) (AC-P06-08, REQ-P06-10).

#### `docs/08-qa/04_GOLDEN_IMAGE_VISUAL_REGRESSION.md` — thêm mục `13. Danh mục golden TC SPEC-P06`
Nguồn: `testdata/golden/curve/manifest.json`.
- `TC-GOLD-CRV-001`: bộ preset fade VN trên G1 — ramp xám đầu ra N09 không giảm, điểm đen khớp `L(0)` (AC-P06-05, REQ-P06-06/-08).
- `TC-GOLD-CRV-002`: curve kênh B nâng đen `(0; 0,10)` — pixel xám `q = 0,05` ngả lam Oklab `h ∈ [230°, 290°]`, `C ≥ 0,02` (AC-P06-07, REQ-P06-09).
- `TC-GOLD-CRV-003`: bộ R30_curve (11 đường cong) trên G1/G2 — hồi quy Curve ΔE00 mean ≤ 0,08, p95 ≤ 0,25, SSIM ≥ 0,998; GPU vs CPU mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0; preview bit-identical export cùng level (AC-P06-11, REQ-P06-13/-14).

#### `docs/08-qa/06_PERFORMANCE_TEST_PLAN.md` — thêm mục `12. Danh mục TC perf SPEC-P06`
- `TC-PERF-CRV-001`: criterion `curve_sample` ≤ 1 ms CPU (AC-P06-10, REQ-P06-12).
- `TC-PERF-CRV-002`: criterion bake 3 LUT 4096 ≤ 0,2 ms CPU; N09 trong Mega-Pass @L2/@L0 24MP ≤ 0,1/0,8 ms (Tier A), ≤ 0,3/2 ms (Tier B), ≤ 1/8 ms (Tier C), VRAM LUT 48 KiB; e2e kéo điểm curve → frame p95 ≤ 16/33/60 ms (Tier A/B/C) (AC-P06-12, REQ-P06-15).

## 3. Ảnh hưởng & kiểm chứng
- Không đổi thuật toán, schema hay mã sản phẩm; `curve.wgsl` và 13 TC đều đã cài đặt và chạy xanh trong các PR T-P06-01…T-P06-13.
- `speclint check specs docs` 0 lỗi.

## 4. Trạng thái
Approved (Tech Lead, theo uỷ quyền của owner). Đã áp dụng §2.1 và §2.2. Đổi số từ CHG-0061 do trùng với `CHG-0061-p10-lens-match-named-files`.
