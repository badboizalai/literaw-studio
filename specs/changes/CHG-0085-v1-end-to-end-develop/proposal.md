---
id: CHG-0085
title: Nối luồng mở ảnh, kết xuất và hiển thị trong Develop
spec: SPEC-P11
status: Approved
owner: Tech Lead
---
# CHG-0085 — Nối luồng mở ảnh, kết xuất và hiển thị trong Develop

## Vấn đề

Rà soát mã trên `main` ngày 2026-12-30 (khi T-U03-14 dừng) cho thấy các phần của Develop đã có và có test riêng, nhưng chưa nối thành luồng chạy được:

- `session::open::open_image` chỉ được gọi trong test. `dev_open_image`, `dev_close_image`, `dev_set_viewport` có trong `05_API_CONTRACTS` nhưng chưa đăng ký.
- `NodeExec` chưa có hiện thực ngoài node giả của test. Các node N05–N19 có hàm CPU/GPU riêng, chưa có bộ thực thi nối đủ chuỗi từ `PreviewPyramid` ra RGBA8 cho preview, hoặc ra `TileSource` cho export.
- `PreviewSink` chưa có hiện thực thật (ADR-012: SharedBuffer trên Windows, ChannelRaw dự phòng).
- `ImageCanvas` chưa được gắn ở đâu trong UI; module `edit` không có vùng ảnh.
- `geom_rotate` và `geom_fit_crop` chỉ là hàm Rust, chưa là command.

T-P11-01…18, T-U04-01…12 và T-U03-14 không có task nào sở hữu phần nối này. T-P11 task mở ảnh ghi `dev_open_image` là phần còn lại.

## Quyết định (duyệt 2026-12-30)

1. Thêm T-P11-19, T-P11-20, T-P11-21, T-P10-19 và T-U04-13. Không đổi REQ, AC hay ngưỡng nào.
2. Làm đường CPU đúng trước, sink ChannelRaw trước. T-P11-21 nối GPU và SharedBuffer. Ngân sách tương tác chỉ được kết luận sau T-P11-21.
3. Preview và export dùng chung một bộ thực thi, để không có hai thứ tự node.
4. T-U03-14 phụ thuộc thêm T-U04-13 và T-P10-19. T-P12-11 và T-P11-16 phụ thuộc thêm T-P11-19.
5. Chỉ tính luồng là xong khi E2E mở một ảnh, thấy khung `final`, kéo một thanh trượt và thấy khung mới.
