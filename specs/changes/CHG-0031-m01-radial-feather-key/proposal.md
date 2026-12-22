---
id: CHG-0031
title: SPEC-M01 — đổi tên khóa `feather` của thành phần `radial` để không trùng `feather` cấp mask
spec: SPEC-M01-mask-engine
status: Approved
owner: Tech Lead, duyệt theo ủy quyền chủ dự án (2026-12-22)
---
# CHG-0031 — Va chạm khóa `feather` giữa mask và `radial`

## 1. Vấn đề (đo được)

`Mask` phẳng hóa (`#[serde(flatten)]`) thành phần gốc `Shape` cùng cấp với các trường mask. Hai trường có **cùng khóa JSON `feather`** nhưng kiểu khác nhau:

- `Mask.feather` — số nguyên 0..=100 (REQ-M01-01/12, σ = 0,02·(f/100)² ℓ);
- `Shape::Radial.feather` — số thực 0..=1 (REQ-M01-05, `α = 1 − smoothstep(1 − f, 1, d)`).

Hệ quả với mask **gốc** `type: "radial"` (contracts `mask_types.rs`, `mask.schema.json`):

- serde: `Mask.feather` (khai báo trước) lấy mất khóa, `Shape::Radial` báo `missing field feather` — thử `{"id":"m0","type":"radial","c":[0,0],"rx":0.001,"ry":0.001,"angle_deg":0,"feather":0}` (proptest TC-UNIT-MASK-001, `crates/literaw-core/tests/mask_params.rs`);
- nếu hai kiểu cùng nhận một giá trị thì 0,5 không thể là `u8` và 50 vượt khoảng `unit` — không có giá trị nào thỏa cả hai ý nghĩa;
- schema `allOf[shape, mask]` có cùng xung đột (`pct` ∧ `unit`).

Thành phần `components[]` kiểu `radial` **không** bị ảnh hưởng (`Component` không có `feather`).

## 2. Đề xuất

Đổi khóa của `radial` thành **`edge`** (vẫn ∈ [0,1], mặc định 0,5, ý nghĩa như `feather` trong REQ-M01-05). Giữ nguyên `Mask.feather` (REQ-M01-12) và `mask_envelope` P02 (`additionalProperties: true`, không nhắc `feather` của radial) — **không** sửa SPEC-P02.

Tệp cần sửa khi duyệt (SPEC-M01 Approved nên chỉ làm sau khi duyệt):

- `spec.md`: REQ-M01-05 (`radial{c, rx, ry, angle, edge}`, `f = max(edge, w_aa/min(rx,ry))`), AC-M01-03 (radial `edge` 0..1);
- `contracts/mask_types.rs` (`Shape::Radial.edge`), `contracts/mask.schema.json` (sinh lại);
- `params/mask.rs` (T-M01-01) và T-M01-04 (`analytic.rs`).

Phương án khác (không chọn): đổi `Mask.feather` → `soft` — làm vỡ REQ-M01-12, `edit.mask.feather` i18n và nhiều AC.

## 3. Trạng thái công việc

T-M01-01 đã hiện thực mọi thứ còn lại; test radial gốc được đánh dấu `#[ignore]` kèm tham chiếu CHG này. Chờ phiên chính duyệt rồi mới đổi `feather`→`edge` và bỏ `#[ignore]`.
