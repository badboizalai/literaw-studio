---
id: CHG-0070
title: "SPEC-P07 — đồng bộ danh mục TC docs/08-qa, đối chiếu TC-UNIT-CURVE-010 (DEC-037), kết quả spike S-P07-1 và theo dõi DEC-058"
spec: SPEC-P07
status: Draft
owner: Imaging Lead
---
# CHG-0070 — Đồng bộ hậu kỳ SPEC-P07 (HSL 8 dải & Color Grading)

## 1. Bối cảnh
Sau khi hoàn tất triển khai `T-P07-01`…`T-P07-15` của `SPEC-P07` (Approved), `T-P07-16` tổng hợp các hạng mục đồng bộ tài liệu hậu kỳ theo `Q-P07-01`, `Q-P07-04`, `Q-P07-06` và `CHG-0016`:
1. Đăng ký 15 TC mới của `SPEC-P07` vào `docs/08-qa/`.
2. Bổ sung đối chiếu `DEC-037(1)` cho `TC-UNIT-CURVE-010` trong `docs/08-qa/02_UNIT_TEST_PLAN.md`.
3. Ghi nhận kết quả số liệu spike `S-P07-1` (`T-P07-15`) đối với `HSL_CONSTS` / `GRADING_CONSTS`.
4. Liên kết CHG hậu kỳ hợp nhất `ops::skin` của P05 sang `protect_weight` (`SPEC-P08`, `DEC-058`).

## 2. Đề xuất thay đổi

### 2.1. Đăng ký 15 TC mới vào `docs/08-qa/` (ADDED)
TC dùng lại không đổi: `TC-UNIT-CURVE-008…011`, `TC-UNIT-CURVE-013`, `TC-INT-PIPE-004`, `TC-INT-PIPE-019`.

#### `docs/08-qa/02_UNIT_TEST_PLAN.md` — thêm mục danh mục TC SPEC-P07
| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-HSL-001 | Thứ tự N11 (`vibsat_apply` → `hsl_apply`) và parity CPU bước đơn | Khớp bước CPU ±1e-6; thứ tự vibsat trước HSL | E | H | P07 (AC-P07-01) |
| TC-UNIT-HSL-002 | Áp dụng Hue/Sat/Lum cho 8 dải màu với cửa sổ raised-cosine và gate cận trung tính | Bảo toàn hướng hue, không gấp khúc (đạo hàm ≥ 0,05), gate triệt nhiễu cận xám | P | H | P07 (AC-P07-03) |
| TC-UNIT-HSL-003 | Chuẩn hóa trọng số 8 dải và biên không âm khi bão hòa/độ sáng cực trị | Không clip âm ngoài quy ước, tổng trọng số mượt quanh vòng sắc | P | H | P07 (AC-P07-04) |
| TC-UNIT-HSL-004 | TAT (Targeted Adjustment Tool): phân bổ trọng số `w ≥ 0,1` về 1–2 dải liền kề khi kéo | Trọng số đúng 1–2 dải lân cận, đổi mượt không nhảy bước | E | H | P07 (AC-P07-07) |
| TC-UNIT-HSL-005 | Nội suy `lerp_hsl` / `lerp_grading` (Amount FR-119) cho thanh trượt và wheel | `t=0 ⇒ A`, `t=1 ⇒ B` (±1e-6); góc wheel nội suy cung ngắn nhất | E | M | P07 (AC-P07-12) |
| TC-UNIT-HSL-006 | Uniform layout `HslParamsGpu` (224 B) và `GradingParamsGpu` (96 B) khớp WGSL qua naga reflect; `is_identity(default) = true` | `size_of` 224/96 B, offset khớp naga | E | H | P07 (contract) |
| TC-UNIT-CG-001 | Color Grading 3 vùng + Global trên xám tổng hợp | Hướng tint ±0,5°, bất biến phơi sáng, Global đều mọi L | E | H | P07 (AC-P07-09) |
| TC-UNIT-CG-002 | Cổng đơn điệu độ sáng Color Grading (`tau_min = 0,22`, `lum_ev = 0,50`, `cg-v1.1` CHG-0048) | Độ dốc log-log nhỏ nhất ở các góc ≥ 0,25 (đo được 0,384) | P | H | P07 (AC-P07-10) |

#### `docs/08-qa/03_INTEGRATION_TEST_PLAN.md` — thêm mục danh mục TC SPEC-P07
- `TC-INT-HSL-001`: N11/N12 mặc định (hoặc chỉ đổi `blending`/`balance` khi wheel = 0) bị bỏ qua (`skipped`, bit-identical); fused vs unfused vibsat+HSL trong Mega-Pass (AC-P07-05, REQ-P07-08).
- `TC-INT-HSL-002`: IPC `dev_color_sample` lấy mẫu ô 5×5 trên patch da/màu và trả trọng số TAT ≤ 10 ms (AC-P07-07, REQ-P07-10).

#### `docs/08-qa/04_GOLDEN_IMAGE_VISUAL_REGRESSION.md` — thêm mục danh mục golden TC SPEC-P07
Nguồn: `testdata/golden/hsl/manifest.json`.
- `TC-GOLD-HSL-001`: Bảo vệ vùng da DEC-037(1) trên G1/G3 — Cam H ±100 giữ hue ≥ Vàng ΔE00 < 0,5; chỉnh Lục/Lam không làm dịch da (`ΔH = 0°`, `ΔC* = 0`) (AC-P07-06, REQ-P07-09).
- `TC-GOLD-HSL-002`: Bộ R40 (31 preset VN/CN) phần HSL trên G1/G3/G4 — GPU vs CPU ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (AC-P07-13, REQ-P07-17).
- `TC-GOLD-CG-001`: Ramp xám 16-bit với `blending = 0`, `l = ±100` — không banding, max ΔL* ≤ 0,50 (AC-P07-10, REQ-P07-14).
- `TC-GOLD-CG-002`: Bộ R40 (31 preset VN/CN) phần Color Grading + chuỗi N11+N12 trên G1/G3/G4 — GPU vs CPU ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (AC-P07-13, REQ-P07-17).

#### `docs/08-qa/06_PERFORMANCE_TEST_PLAN.md` — thêm mục danh mục TC perf SPEC-P07
- `TC-PERF-HSL-001`: Benchmark `mega_hsl` (N11+N12 bật/tắt @L2 ≤ 0,6 ms, @L0 ≤ 4 ms trên Tier B) và e2e `hsl_drag.spec.ts` slider/wheel → frame p95 ≤ 16 / 33 / 60 ms (Tier A/B/C), ngưỡng hồi quy 10 % (AC-P07-14, REQ-P07-18).

### 2.2. Đối chiếu `TC-UNIT-CURVE-010` theo `DEC-037(1)` (MODIFIED)
Trong `docs/08-qa/02_UNIT_TEST_PLAN.md` (§2, dòng `TC-UNIT-CURVE-010`), giữ nguyên ghi chú band da Oklab tâm 58° ±22° (`Q-P05-09`) và bổ sung đối chiếu mục tiêu đánh giá da `DEC-037(1)` (CIELAB D50 `h_ab` 42–55°, tâm 48°, `C*` 18–28) dùng tại `SPEC-P07` (`REQ-P07-09`, `AC-P07-06`, `skin_shift`).

### 2.3. Ghi nhận kết quả spike `S-P07-1` (`Q-P07-04`)
- Báo cáo số liệu `T-P07-15` (`spikes/hsl-tuning`, 31 preset VN/CN trên chart tổng hợp 256 pixel) xác nhận bộ hằng hiện tại `hsl-v1.0` (`hue_frac = 0,30`, `lum_ev = 1,00`, `gate_lo = 0,01`, `gate_hi = 0,04`) và `cg-v1.1` (`kappa = 0,15`, `lum_ev = 0,50`, `tau_min = 0,22`, `tau_span = 0,20`, đã cập nhật qua `CHG-0048`) đều đạt mọi cổng toán học (`đạo hàm ≥ 0,05`, `độ dốc log-log ≥ 0,25`, `banding ΔL* ≤ 0,50`, `BR-013` da ΔE00 p95 ≤ 8,0).
- **Không đổi hằng số** tại thời điểm này (không tăng `HSL_IMPL_VERSION` / `CG_IMPL_VERSION`). Việc đóng băng chính thức trước Beta (S8) chờ ảnh G3/G4 RAW thực và vòng chấm mù bởi Trend Curator + Imaging Lead.

### 2.4. Theo dõi hợp nhất `ops::skin` sau `SPEC-P08` (`Q-P07-01` / `DEC-058`)
- Hạng mục hợp nhất `SkinBand` v1 (Oklab 58° ±22° tại `SPEC-P05` N10/N11) sang `literaw_color::skin::protect_weight` (CIELAB D50 tại `SPEC-P08` N13) đã được mở riêng tại `specs/changes/CHG-0068-p05-skin-band-protect-weight/proposal.md` (`status: Draft`, chờ `IMP-COL-008`). Không mở CHG trùng lặp cho `SPEC-P05`.

## 3. Ảnh hưởng & kiểm chứng
- Không thay đổi `SPEC-P07/spec.md` (Approved), không đổi schema hay mã sản phẩm.
- `speclint check specs docs` 0 lỗi.

## 4. Trạng thái
Draft — chờ Imaging Lead / QA duyệt để áp dụng cập nhật `docs/08-qa/`.
