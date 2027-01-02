---
id: CHG-0111
title: "SPEC-F04 — Bổ sung loại job nhập preset XMP"
spec: SPEC-F04
status: Approved
owner: Tech Lead
---
# CHG-0111 — Loại job nhập preset XMP

## Bối cảnh

REQ-L02-20 yêu cầu nhập nhiều tệp hoặc một thư mục dưới dạng job nền có tiến độ và có thể hủy. Danh sách loại job của REQ-F04-21 cần bổ sung giá trị dành cho tác vụ này. SPEC-L02 và CHG-0107 yêu cầu duyệt thay đổi đó trước khi triển khai T-L02-05.

## Thay đổi đề xuất

- Bổ sung `JobKind::PresetImportXmp`, tuần tự hóa thành `"preset.import_xmp"`, vào danh sách của REQ-F04-21. Giữ nguyên tên các loại job hiện có.
- Áp dụng các quy tắc hiện hành cho tiến độ, hủy và sự kiện kết thúc. Payload JSON của `job://done` tối đa 16 KB theo REQ-F04-08. Sự kiện chỉ mang số mục thành công, trùng, lỗi và coverage trung bình. Báo cáo từng tệp được lấy qua `preset_import_xmp_batch_result` theo hợp đồng SPEC-L02.
- Khi triển khai, tăng minor `apiVersion` theo REQ-F04-20 và sinh lại schema IPC cùng bindings TypeScript. Giữ chữ ký hiện hành của `preset_import_file`.

## Kiểm chứng sau khi duyệt

TC-INT-XMP-002 kiểm giá trị JSON của loại job, tiến độ, hủy, báo cáo lô có cả tệp thành công và tệp lỗi, cùng giới hạn 16 KB của payload `job://done`. Chạy `gen-contracts` để đối chiếu schema và bindings đã sinh, rồi chạy `capability-audit` để kiểm quyền gọi các lệnh mới.

## Duyệt

Tech Lead duyệt ngày 2027-01-02 theo ủy quyền của chủ dự án. Hủy giữa chừng giữ các preset đã nhập xong và báo rõ số còn lại.
