---
id: CHG-0096
title: "SPEC-L01 — Phân lớp preset và Amount cho 3 lá N16 v1 (seed = never)"
spec: SPEC-L01
status: Draft
owner: Tech Lead
---
# CHG-0096 — Phân lớp preset và Amount cho 3 lá N16 v1 (`SPEC-L01`)

Chờ Tech Lead duyệt (cùng với [CHG-0095](../CHG-0095-p02-effects-v1-delta/proposal.md) cho `SPEC-P02`). Chưa sửa hợp đồng `SPEC-L01` hay `crates/literaw-preset/src/rules.rs` trước khi được duyệt.

## Bối cảnh

[CHG-0092](../CHG-0092-approve-effects/proposal.md) đã duyệt [SPEC-L03](../../features/SPEC-L03-effects/spec.md) (REQ-L03-06, REQ-L03-21, AC-L03-12) và [schema-extension.md](../../features/SPEC-L03-effects/contracts/schema-extension.md), trong đó bổ sung 3 lá vào `DevelopParams.effects` qua CHG-0095. Theo [amount-rules.md](../../features/SPEC-L01-preset-engine/contracts/amount-rules.md), `TC-UNIT-PRESET-021` kiểm tra mọi lá của `params_schema()` phải có phân lớp trong bảng L01, nên cần CHG riêng cho `SPEC-L01` (đang `Approved`).

## Thay đổi đề xuất

Cập nhật [amount-rules.md](../../features/SPEC-L01-preset-engine/contracts/amount-rules.md) và `crates/literaw-preset/src/rules.rs`:

| JSON Pointer | Nhóm preset | Lớp preset | Loại Amount | Ghi chú |
|---|---|---|---|---|
| `/effects/grain/seed` | — | `never` | `discrete` | Thuộc ảnh (Q5 SPEC-L03); preset không ghi đè seed và virtual copy giữ seed nguồn |
| `/effects/vignette/highlights` | `effects` | `yes` | `lerp` | Khoảng `0..100`, bước 1, mặc định `0` |
| `/effects/glow/mode` | `effects` | `yes` | `discrete` | `bloom` \| `orton`, mặc định `bloom` (dùng `discrete` theo P02 CHG-007; `none` là alias cũ) |

Chi tiết cập nhật tài liệu và mã:

1. **`amount-rules.md` §1 (Nhóm `effects`):** ghi rõ `effects.{grain, vignette, glow, halation}.*` ngoại trừ `effects.grain.seed`.
2. **`amount-rules.md` §2 (Lá lớp `never`):** thêm `effects.grain.seed`.
3. **`amount-rules.md` §3 (Loại Amount `discrete`):** bổ sung `effects.glow.mode` vào danh sách ví dụ enum rời rạc.
4. **`crates/literaw-preset/src/rules.rs`:** đặt nhánh `["effects", "grain", "seed"] => return Some((PresetClass::Never, None))` trước nhánh wildcard `["effects", "grain" | "vignette" | "glow" | "halation", _] => Effects`.

Ghi chú tương thích `SPEC-L02`: sau khi CHG-0095/0096 được duyệt, L02 có thể ánh xạ `/effects/vignette/highlights`; `PostCropVignetteStyle` tiếp tục đi theo nhánh xấp xỉ của L02 vì v1 dùng vignette kiểu exposure cố định.

## Tiêu chí duyệt

- `TC-UNIT-PRESET-021` xanh trên toàn bộ lá của `params_schema()` sau khi áp CHG-0095.
- `TC-UNIT-FX-011` xác minh `/effects/grain/seed` có lớp `never` và bị loại khi tạo/áp preset, trong khi `/effects/vignette/highlights` (`lerp`) và `/effects/glow/mode` (`discrete`) thuộc nhóm `effects` lớp `yes`.
