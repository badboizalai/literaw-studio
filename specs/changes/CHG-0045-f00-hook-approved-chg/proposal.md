---
id: CHG-0045
title: Hook khóa spec cho phép áp dụng CHG đã duyệt
spec: SPEC-F00
status: Approved
owner: Tech Lead (chủ dự án duyệt trực tiếp, 2026-12-23)
---
# CHG-0045 — REQ-F00-17 chặn cả việc áp dụng CHG đã duyệt

## Vì sao
Hook chặn mọi lần sửa `spec.md` có `status` ≥ Approved, kể cả khi CHG cho đúng spec đó đã duyệt. Bước cuối của quy trình (đưa nội dung đã duyệt vào spec) vì vậy không làm được qua Edit/Write (gặp ở T-P09-10, CHG-0043).

## Đề xuất
### MODIFIED
- REQ-F00-17: thêm ngoại lệ — cho phép khi nhánh hiện tại thêm hoặc sửa một `specs/changes/CHG-nnnn-*/proposal.md` có `status: Approved` và `spec` trùng `id` của spec đang sửa. Không đọc được git ⇒ vẫn chặn.
- AC-F00-13: thêm ca CHG Approved cùng spec ⇒ cho phép; CHG Draft hoặc CHG của spec khác ⇒ chặn.

## Rủi ro
Hook không kiểm được ai đã đổi `status` sang Approved, cũng không so nội dung sửa với CHG. Người điều phối vẫn phải rà diff của spec trong PR; `speclint locked` ở CI giữ nguyên.
