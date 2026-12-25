# Nhóm theo người — pipeline, chỉ số, lưu trữ, riêng tư (SPEC-U08; DEC-108, DEC-109)

> **Hoãn v1.x (CHG-0065).** Không hiện thực ở v1: chưa có model `face_embed` qua license gate (REQ-M02-26, Q-15) và chưa có ý kiến Legal (Q-14). Tài liệu giữ làm thiết kế; trước khi làm phải mở CHG xác nhận model và căn cứ pháp lý.

## 1. Điều kiện bật
- Cờ build/runtime `batch-face-group` **và** model task `face_embed` trong `models/models.lock.json` có 3 license (code, weights, dataset) cho phép thương mại, verdict GREEN hoặc YELLOW đã duyệt (SPEC-F00/M02 license gate). Chưa có ứng viên → tính năng ẩn (REQ-U08-12; Q-15).
- Đồng ý theo thư mục (REQ-U08-13), lưu trong `faces.db`.

## 2. Pipeline
1. `FaceSet` từ M03 (bbox, 478 landmark, `faceId`, cờ chất lượng) — dùng `AiResultCache`.
2. Lọc mặt: cạnh bbox ≥ 48 px trên ảnh phân tích, yaw ≤ 45°, cờ chất lượng OK; mặt bị loại không tham gia gom.
3. Căn chỉnh: similarity transform từ 5 điểm (2 tâm mắt, mũi, 2 khóe miệng — lấy từ landmark M03) về khung 112×112 chuẩn.
4. Embedding: vector f32 chuẩn hoá L2 (kích thước theo model); fp32 mặc định (DEC-052).
5. Gom cụm: agglomerative average-linkage, khoảng cách `1 − cos`, dừng khi khoảng cách liên cụm > `τ` (từ manifest model, hiệu chỉnh trên tập dev tách biệt FACE-GROUP-300). Đầu vào sắp theo `(imageId, faceId)` → tất định; hòa khoảng cách phá bằng thứ tự.
6. Mặt chính của ảnh: diện tích bbox lớn nhất và ≥ 1,5 × mặt lớn thứ hai; ngược lại ảnh vào `multi_or_none` ("Ảnh nhóm/không xác định"). Ảnh vẫn được liệt kê "cũng xuất hiện" trong nhóm của các mặt phụ (chỉ xem, không áp thiết lập).
7. Sửa tay: `Rename`, `Merge` (must-link), `Move` (must-link với nhóm đích + cannot-link với nhóm cũ), `Hide`. Gom lại (ảnh mới) giữ ràng buộc; `groupId` ổn định bằng ghép Hungarian theo tâm cụm cũ.

## 3. Chỉ số chấp nhận (FR-137 "gom đúng ≥ 90 %")
- **BCubed F1 ≥ 0,90** trên FACE-GROUP-300 (300 ảnh, ≥ 12 người, ảnh cưới/kỷ yếu/studio, nhãn người, phân bố Monk 1–10); tính trên ảnh có mặt chính.
- Công bằng: |F1(Monk 1–4) − F1(Monk 8–10)| ≤ 0,05 (và với 5–7).
- Tất định: 2 lần chạy (CPU, GPU) cho cùng phân hoạch.

## 4. Lưu trữ — `%LOCALAPPDATA%\LiteRAW\faces\faces.db`
| Bảng | Trường | Ghi chú |
|---|---|---|
| `consent` | `folder_id`, `granted_at` | |
| `face` | `image_id`, `face_id`, `bbox_norm`, `emb_blob` (DPAPI), `crop_blob` (WebP 96 px, DPAPI), `model` | không đường dẫn |
| `group` | `group_id`, `folder_id`, `label_blob` (DPAPI), `hidden`, `centroid_blob` (DPAPI) | |
| `constraint` | `kind` (must/cannot), `a`, `b` | |
- DPAPI `CryptProtectData` phạm vi người dùng hiện tại; Linux dev: khóa tệp cục bộ (chỉ build dev/test).
- Không bao giờ: sidecar, tệp xuất (EXIF/XMP), preset, `queue.json`, log, gói chẩn đoán (F06 loại trừ thư mục `faces\`), crash report, telemetry, mạng.
- Xóa: `face_data_delete` (thư mục/toàn bộ), khi rút đồng ý, khi U02 gỡ thư mục; `VACUUM` sau xóa để không còn dữ liệu trong trang tự do.

## 5. Ghi chú pháp lý (cần Legal trước khi bật — Q-14)
Embedding khuôn mặt là dữ liệu sinh trắc học, thuộc dữ liệu cá nhân nhạy cảm theo Luật 91/2025/QH15 (BLK-011, RISK-013). Chủ thể dữ liệu là **người trong ảnh**; người dùng app là bên xử lý. Spec đề xuất: đồng ý trong app + điều khoản trong chính sách riêng tư + bài hướng dẫn khuyến nghị nhiếp ảnh gia ghi nhận đồng ý của khách; tính năng mặc định tắt.
