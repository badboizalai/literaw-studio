---
id: CHG-007
title: Kiểu Amount mới `lerp_mired`/`lerp_polar`/`discrete` + trường `look.skin_protect_scope {lut, color_stack}`
spec: SPEC-P02
status: Review            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Imaging Lead (C) · Trend Curator (C)
---
# CHG-007 — Kiểu Amount mới + phạm vi `skin_protect`

> Nguồn quyết định: DEC-092 (kiểu Amount mới + `look.skin_protect_scope`), DEC-058/DEC-037 (`protect_weight`), DEC-059 (`lerp_polar`). Spec đích: SPEC-P02 (v0.x → bump minor, sau CHG-006) và SPEC-P08 (công thức `color_stack`). Đồng bộ SPEC-L01 (REQ-L01-05, REQ-L01-11; Q1, Q2), SPEC-P05 (WB mired), SPEC-P07 (grading cực).

## Vì sao
- P02 `AmountRule` hiện có `lerp | lerp_points | scale | none`. L01 cần nội suy Amount đúng bản chất tham số: nhiệt độ màu theo **mired** (`lerp_mired`), cặp hue/saturation của grading theo **vector cực** (`lerp_polar`, tránh nội suy hue qua 0°/360°), và tham số rời rạc (`discrete`, thay cho tên `none` gây nhầm "không nội suy").
- `look.skin_protect` hiện chỉ giảm look/LUT tại N13 (REQ-P08-10). Preset có HSL/grading mạnh làm lệch da ở N11–N12 mà `skin_protect` không đỡ được ⇒ cần phạm vi tường minh.

## Ảnh hưởng
- **SPEC-P02:** `AmountRule` (`params_types.rs`, `params.d.ts`, `params.schema.json` `x-literaw.amount`) thêm `lerp_mired`, `lerp_polar`, `discrete`; `none` → `discrete` (alias đọc `none` ở schema cũ, ghi ra `discrete`); gen lại schema/types; `look` thêm `skin_protect_scope`. Không đổi thứ tự node.
- **SPEC-P08:** N13 đọc `look.skin_protect_scope`; `lut` (mặc định) giữ REQ-P08-10; `color_stack` trộn về **đầu vào N11**: `x_out = x₁₃ + (x₁₁ − x₁₃)·(P/100)·w(x₁₁)`. Cache key N13 thêm `skin_protect_scope`; N13 `color_stack` phụ thuộc đầu vào N11 (dirty từ N11).
- **SPEC-L01:** `amount-rules.md` tham chiếu CHG này; REQ-L01-05/11 bỏ chữ "đề xuất" sau khi Approved. **SPEC-P13:** sidecar `look.skin_protect_scope` (enum), không đổi version nếu trường tuỳ chọn có mặc định `lut`.
- **TC:** TC-UNIT-PIPE (kiểu Amount mới, schema gen), golden da Δh ≤ 8° với `color_stack` (G3, SYN-LOOK), cache key N13.

## Delta yêu cầu
### ADDED
- REQ-P02-42 (đề xuất) (Ubiquitous): `x-literaw.amount` SHALL nhận một trong `lerp`, `lerp_mired`, `lerp_points`, `lerp_polar`, `scale`, `discrete`; schema cũ có `none` SHALL đọc như `discrete`.
- REQ-P02-43 (đề xuất) (Ubiquitous): `look.skin_protect_scope` SHALL ∈ {`lut`, `color_stack`}, mặc định `lut`; thiếu trường ⇒ `lut`.
- REQ-P08-30 (đề xuất) (State): WHILE `look.skin_protect_scope = color_stack` ∧ `look.skin_protect = P > 0`, N13 SHALL trộn về đầu vào N11 theo công thức trên với `w` = `protect_weight` (DEC-037/058).

### MODIFIED
- REQ-P08-10: áp cho `skin_protect_scope = lut` (mặc định); `color_stack` theo REQ-P08-30 (đề xuất).
- `AmountRule`: `None` → `Discrete`.

## Rủi ro & phương án lui
- **`color_stack` cũng giảm chỉnh HSL tay của người dùng trên da** (L01 Q2): chỉ bật khi preset đặt scope; chỉnh tay không tự đổi scope; UI ghi rõ trong tooltip.
- **Đổi tên `none` → `discrete`** có thể lệch preset/schema cũ: giữ alias đọc `none`.
- **Lui:** giữ `skin_protect_scope` luôn `lut`, L01 dùng `lerp` cho WB/grading (chấp nhận nội suy kém chính xác).

## Tasks
- T-P02-CHG7-01 — `AmountRule` + `skin_protect_scope`, gen schema/types, test alias `none` (Sonnet, medium).
- T-P08-CHG7-01 — N13 `color_stack`, cache key, golden da (Sonnet, high).
- Sau duyệt: SPEC-P02 → bump minor; SPEC-P08 → v0.2.

## Duyệt
PM: ___  Tech Lead: ___  Imaging Lead: ___
