---
id: CHG-0046
title: SPEC-U04 — geom_view_map trả E_INVALID_STATE trước khi decode; gen chung cho hai variant
spec: SPEC-U04
status: Approved
owner: Phiên chính (duyệt theo ủy quyền chủ dự án, 2026-12-24)
---
# CHG-0046 — Đồng bộ `contracts/ipc-view.md` với CHG-0044

Đi kèm CHG-0044 (mỗi proposal chỉ mang một spec). Chỉ sửa `contracts/ipc-view.md`, không đổi `spec.md`.

## 1. Vấn đề

- `geom_view_map` cần kích thước ảnh, chỉ có sau khi decode xong. Phiên mở trước đó (REQ-P11-02), nên lệnh có thể được gọi khi chưa tính được ma trận. §1 chỉ ghi `E_NOT_FOUND`.
- §2 ghi khung Before mang `gen` của generation riêng, trái với quyết định ở CHG-0044 §4.

## 2. Thay đổi

1. §1, `geom_view_map`: thêm lỗi `E_INVALID_STATE` khi ảnh chưa decode xong. UI gọi lại sau khung đầu tiên.
2. §2, `dev://preview-frame`: `gen` là một bộ đếm chung mỗi phiên; UI bỏ khung cũ theo từng `variant`.

## 3. Ảnh hưởng

Mã đã có ở T-U04-06 (PR #333), `E_INVALID_STATE` đã nằm trong tập mã lỗi của F04. T-U04-09 cần xử lý lỗi này khi lấy ma trận cho mask.
