# IPC tông da v1 — SPEC-R03

Dùng hợp đồng R01 `ipc-retouch-skin.md` cho cấu trúc lệnh, phân tích mặt, phiên bản, History và lỗi F04. Phần R03 được thêm khi hiện thực T-R03-09, qua tauri-specta và gen-contracts.

## 1. `ret_apply_auto`

Vào `{sessionId, level:"light"|"natural"|"studio", faceIds?, contextId?, skinTone?}`. `skinTone` nhận các giá trị sau.

| Wire `skinTone` | `skin_tone.params.preset` và L01 `retouch_recipe.skin_tone` |
|---|---|
| `keep` | `keep` |
| `cool` | `cool_white` |
| `warm` | `warm_white` |
| `cream` | `cream` |
| `honey` | `honey` |

- Level và Context Profile theo spec §6.1; màu mặc định `keep`. Vắng `skinTone` giữ các lớp tông đang có; gửi `keep` gỡ lớp tông tự động thuộc các mặt đủ điều kiện. Chỉ thay lớp `auto:true` của thao tác theo type + mặt và ghi một bước History. Lớp thủ công giữ nguyên. Level 0 của caller dùng `ret_layer_delete` theo R01.
- L01 dùng id lưu ở cột phải. Khi áp recipe opt-in, ánh xạ mức 1–3 sang wire; áp Amount từ recipe và hệ số `min(t, 1)` theo L01, qua cùng logic nội bộ trong một patch. Level 0 của recipe không tạo lớp. Phạm vi mã hóa hai giá trị mới là IPC; không đổi file preset.
- Giữ kết quả R01 `{layerIds, paramsVersion, metrics, skipped}`; thêm `toneNotices?: [{faceId, reason}]` cho `ctx_blocked` (tông tự động bị chặn theo §6.1) và `body_mask_unavailable` (fallback). Các info này chỉ mô tả phần R03; khuôn mặt vẫn có thể nhận các lớp khác. Mặt bị bỏ qua dùng `skipped` và lý do đã có của R01.

## 2. `ret_layer_upsert` và `ret_get_metrics`

- Thêm ba type theo `skin_tone.schema.json` vào upsert R01. Giữ `faceRef` trên wire, ghi `face_ref` cùng cấp `ai` trong sidecar P13. Dùng id M03 hiện tại 16 hex ở runtime; `face_ref` cũ phân giải theo P13 trước khi render. Chỉ lưu kiểu lớp đã xác thực và dùng mask AI theo mặt đã phân tích. Chỉnh tay có thể dùng mask mặt độ tin cậy thấp với info của R01.
- Từ chối payload sai hoặc tông chưa qua gate khi người dùng chọn tông mới bằng `E_INVALID_ARG` với JSON Pointer (`/skinTone`, `/layer/params/preset` hoặc đường dẫn trường sai). Lớp đã lưu hợp lệ giữ id và bảng v1 để có thể mở lại; lớp legacy thiếu liên kết hoặc tham số cần thiết thì passthrough và bảo toàn dữ liệu. Round-trip không ghi lại chỉ vì mở ảnh.
- Kết quả upsert giữ phong bì R01; bổ sung `toneNotices` tùy chọn khi fallback thân. Dùng `E_NOT_FOUND`, `E_INVALID_STATE`, `E_NO_FACE` và `E_MODEL_REQUIRED` theo `require_faces`/R01. Mọi mã lỗi dùng key `common.error.*` sẵn có. Fallback và chặn theo ngữ cảnh dùng chuỗi info spec §6.2.
- `ret_get_metrics` giữ shape và debounce R01. `mean_dlab: [f32; 3]` là ΔL* trung bình có dấu, |Δh_ab| (độ) và |ΔC*ab| trung bình trên da, đo trong Lab D50 qua MT-1 của P04 như test P07. `face_neck_de: Option<[f32; 2]>` là `[before, after]` cho ΔE00 giữa màu trung bình mặt và cổ, trước/sau chồng lớp da; R06 đọc hai phần tử theo thứ tự này. `tone_preset: Option<String>` dùng id hiệu lực (null nếu vắng lớp đang tác động), `tone_amount: u8` là mức hiệu lực 0–100. Trả IPC theo camelCase của R01. Số đo chỉ cục bộ và theo phiên bản hiện tại.
