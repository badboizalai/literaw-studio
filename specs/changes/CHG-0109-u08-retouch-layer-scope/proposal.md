---
id: CHG-0109
title: Phạm vi lớp retouch khi chép, dán và đồng bộ hàng loạt
spec: SPEC-U08
status: Approved
owner: Tech Lead
---
# CHG-0109 — Phạm vi lớp retouch khi chép, dán và đồng bộ hàng loạt

## Vấn đề

T-U08-08 yêu cầu đối chiếu kiểu lớp R01–R04 đã duyệt trước khi hiện thực. [Hợp đồng nhóm chép](../../features/SPEC-U08-batch-sync-group-queue/contracts/copy-groups.md) cho chép các lớp R01–R04 trừ lớp vẽ tay, đồng thời loại tọa độ sửa nốt trên ảnh chủ. [SPEC-U08 §2](../../features/SPEC-U08-batch-sync-group-queue/spec.md) đưa môi vào retouch hàng loạt tự động. REQ-U08-07 bắt buộc giới hạn theo ngữ cảnh đích bằng `limit(LimitSource::Sync)`.

| Spec | Lớp đã duyệt | Hệ quả với đồng bộ |
|---|---|---|
| [R01](../../features/SPEC-R01-skin-smoothing/contracts/skin_smooth.schema.json) | `skin_smooth`, `dnb_manual` | Có thể chuyển cường độ làm mịn theo mặt. Lớp làm mịn dùng mask riêng của ảnh chủ cần loại khi lớp đó không có tham chiếu mặt để chọn lớp nguồn. Lớp D&B vẽ tay đã nằm trong danh sách loại trừ. |
| [R02](../../features/SPEC-R02-blemish-wrinkle-dark-circle/contracts/blemish.schema.json) | `blemish`, `dark_circle` | `blemish` yêu cầu `params.spots`. Mỗi điểm được áp có tọa độ đích và nguồn vá `src` của chính ảnh đó. Bỏ cả trường làm lớp sai hợp đồng, còn dùng mảng rỗng chỉ chuyển được cài đặt và không xử lý điểm nào. |
| [R03](../../features/SPEC-R03-skin-tone-unify/contracts/skin_tone.schema.json) | `skin_even`, `skin_redness`, `skin_tone` | Các lớp có tham chiếu mặt và có tham số cường độ phù hợp với `limit(Sync)`. |
| [R04](../../features/SPEC-R04-eyes-teeth-lips/contracts/eye_mouth.schema.json) | `eye_enhance`, `teeth_whiten`, `lip_color` | REQ-R04-12 dành `lip_color` cho chỉnh tay và schema cố định `auto: false`. R06 chỉ định nghĩa trần tự động R04 cho sáng mắt, khử mạch đỏ, độ nét mắt và trắng răng. `LimitParams` của T-R06-05 chỉ nhận hai lớp mắt và răng. |

## Đề xuất

1. Sửa phạm vi retouch hàng loạt trong SPEC-U08 §2 và bảng trong `copy-groups.md`. Danh sách lớp được chuyển gồm `skin_smooth` gắn với mặt chính, `blemish`, `dark_circle`, `skin_even`, `skin_redness`, `skin_tone`, `eye_enhance` và `teeth_whiten`. Thêm `lip_color` vào danh sách loại trừ và giữ các lớp môi đã chỉnh trên ảnh đích.
2. Làm rõ quy tắc chuyển `blemish` trong `copy-groups.md`. Lấy cường độ và cấu hình dò từ mặt chính. Tạo các điểm tự động và nguồn vá bằng đường R02 trên từng ảnh đích, theo điều kiện tự chọn hiện hành của R02 và ngữ cảnh đích. Giữ các quyết định tay đã lưu ở đích. Chuyển đề xuất mới qua `limit(Sync)` và lưu cùng giao dịch History của lô. Nếu chưa có đường tạo điểm tự động theo R02 cho ảnh đích, ghi rõ phụ thuộc trong T-U08-08 trước khi bật nhóm.
3. Bổ sung phạm vi tích hợp vào `Files` của T-U08-08. `commands/batch.rs` hiện từ chối nhóm `retouch` và chưa chuyển Amount hoặc dữ liệu mặt vào đường áp lô. Phía UI cần chuyển Amount từ `CopyGroupsDialog.svelte` qua `BatchControls.svelte` và cho phép ghi nhớ nhóm trong `store.svelte.ts`. Dùng lại các trường IPC đã có. Xác định đường lấy `FaceSet` của ảnh đích chưa mở trước khi nối nhóm vào UI.

## Ảnh hưởng và kiểm chứng

- FR-138, REQ-U08-07, REQ-U08-18, AC-U08-05 và AC-U08-14. Giữ hệ số Amount 0–150 %, ngưỡng theo ngữ cảnh đích và ngân sách NFR-012.
- Sau duyệt, thêm vào TC-INT-BAT-004 fixture có lớp môi ở cả ảnh chủ lẫn ảnh đích, kiểm tra lớp môi đích giữ nguyên và giá trị lớp được chuyển vẫn bị kẹp theo ngữ cảnh.
- Sau duyệt, bổ sung vào TC-INT-BAT-010 kiểm tra Amount đi qua IPC, điểm vá thuộc tọa độ ảnh đích, quyết định tay ở ảnh đích còn nguyên và ảnh không có mặt chỉ bỏ nhóm retouch. TC-PERF-BAT-004 tiếp tục đo luồng 100 ảnh đến khi xuất trên Tier B.
- Rủi ro hiệu năng nằm ở phân tích mặt và dò điểm trên ảnh đích. Đo đường đầy đủ khi các phụ thuộc đã sẵn sàng.

## Duyệt

Tech Lead duyệt ngày 2027-01-02 theo ủy quyền của chủ dự án, cả ba mục, với điều kiện:

- Hộp thoại chọn nhóm nói rõ nhóm retouch không gồm màu môi (vi và en).
- Không sao chép tọa độ điểm mụn hoặc nguồn vá của ảnh chủ sang ảnh đích trong mọi trường hợp.
- Nếu chưa có đường dò điểm tự động cho ảnh đích, bật các lớp còn lại và báo `blemish` là chưa hỗ trợ trong kết quả lô; không bỏ qua im lặng.
