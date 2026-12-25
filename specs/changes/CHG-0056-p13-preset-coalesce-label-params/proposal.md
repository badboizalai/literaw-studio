---
id: CHG-0056
title: History gộp 3 s cho entry preset và nhận label_params (cộng thêm)
spec: SPEC-P13-sidecar-history
status: Approved
owner: Tech Lead (phiên chính duyệt theo ủy quyền chủ dự án, 2026-12-24)
---
# CHG-0056 — Cửa sổ gộp 3 s cho preset, `ParamChangeLite.label_params`

## Lý do
SPEC-L01 (Approved, CHG-0051; DEC-090) cần chỉnh Amount trong 3 s gộp vào entry `preset_apply`. REQ-P13-18 hiện cố định 800 ms, và `ParamChangeLite` không chuyển được `label_params` (schema sidecar đã có trường này, mã ghi `None`).

## Thay đổi đề xuất
1. **REQ-P13-18:** cửa sổ gộp là **3 000 ms** khi `source = preset` và `coalesce_key` của thay đổi trùng `coalesce_key` của entry đầu; mọi trường hợp khác giữ 800 ms. Các luật còn lại (giữ `old` đầu, bỏ entry không đổi) giữ nguyên.
2. **`ParamChangeLite`** (`contracts/sidecar_types.rs`): thêm `label_params: Option<serde_json::Map<String, Value>>`. `record` ghi vào entry mới; khi gộp, giá trị `Some` mới thay giá trị cũ, `None` giữ nguyên.

## Ảnh hưởng
- Không đổi định dạng sidecar hay schema.
- Nơi dựng `ParamChangeLite` thêm `label_params: None`.
- Phía P02: CHG-0057.
- Hiện thực ở T-L01-05, sau khi CHG này được duyệt.

## Test
`source = preset`, cùng key: cách 2,9 s → 1 entry, `label_params` là của lần sau; cách 3,1 s → 2 entry. `source = ui` giữ ngưỡng 800 ms (AC-P13-14).
