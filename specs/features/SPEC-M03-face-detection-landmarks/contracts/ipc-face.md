# IPC, graph node, sidecar — SPEC-M03

## 1. Command
| Command | Input | Output | Lỗi |
|---|---|---|---|
| `ret_analyze_faces` | `{sessionId, groupMode?: boolean}` | `{faces:[{faceId:string /*hex u64*/, bbox:{x,y,w,h} /*chuẩn hóa*/, confidence, landmarksCount: 0\|478, sizeClass:'large'\|'medium'\|'small'\|'tiny', quality:{tooSmall, profile, occludedPartial, lowLight, cutByFrame}}], rejectedCount, fromCache:boolean, ms}` | `E_MODEL_REQUIRED`, `E_MODEL_INTEGRITY`, `E_AI_FAILED`, `E_CANCELLED` |
| `ret_face_landmarks_stream` | `{sessionId, faceIds:string[]}` + tham số top-level `channel: Channel<Bin>` (F04 REQ-F04-12, CHG-010) | `()` — dữ liệu qua kênh nhị phân §2 | `E_NOT_FOUND`, `E_INVALID_STATE` (chưa có `FaceSet`) |
- `ret_analyze_faces` dài (> 100 ms khi chưa cache) → theo REQ-F04-10: trả `{jobId}` (JobKind `ai`, REQ-F04-21) nếu không có cache; `job://done.summary` chứa payload trên. Có cache → trả trực tiếp (≤ 5 ms).
- `E_NO_FACE` **không** trả ở `ret_analyze_faces` (mảng rỗng là kết quả hợp lệ); chỉ trả ở command cần mặt (`ret_apply_auto`, `ret_liquify_set`…).
- JSON ≤ 16 KB: 64 mặt × ~200 byte ≈ 13 KB (kiểm với 64 mặt, vượt quy mô ảnh nhóm 50 người của bộ eval). Mặt vượt giới hạn landmark (16, hoặc 32 khi "Ảnh nhóm" — REQ-P02-31) vẫn có trong `faces` với `landmarksCount: 0`.

## 2. Kênh nhị phân `LANDMARKS` (SPEC-F04 `binary-frames.md`)
```
header (16 B, F04 §1, little-endian): magic "LRAW", version u16=1, kind u8=5 (LANDMARKS), flags u8 (bit0 last-in-stream), seq u32, body_len u32
body: count u16, _pad u16, rồi lặp count lần: faceId u64, n u16 (=478), _pad u16, n × (x f32, y f32, z f32) chuẩn hóa analysis space
```
- `kind = 5` là số dự phòng kế tiếp trong registry F04 §2; T-M03-10 đăng ký dòng `5 | LANDMARKS | SPEC-M03 | …` theo đúng quy tắc của bảng đó ("đăng ký bằng PR sửa bảng này"). Khung 64 mặt ≈ 16 + 4 + 64 × (12 + 478 × 12) ≈ 368 KB < 32 MB (F04 §3).
- Chỉ phục vụ overlay FR-104; không ghi ra đĩa từ UI; UI giải phóng khi đóng overlay.

## 3. Graph node (SPEC-P02 REQ-P02-23…32, đã merge `literaw-core::graph::registry` — spec Q6)
| Node | Kind | Inputs | Sections hash | Cache | Ghi chú |
|---|---|---|---|---|---|
| `A01` AnalysisImage | Mixed | source pyramid | `geometry.orientation`, `lens.profile` (chỉ id/profile, không slider %) | Normal | độc lập tham số sáng tạo |
| `A02` FaceAnalysis | Ai | A01 | `ai.face` (group_mode, thresholds) | High (+ AiResultCache đĩa) | output `FaceSet` |
- N14/N15 thêm input `A02` (qua M04 `A03`/`A04`). `PathToNodeMap`: `/ai/face/*` → A02.

## 4. Sidecar (SPEC-P13 REQ-P13-27…32, DEC-151 — spec Q7)
```json
"params": { "ai": { "face": { "group_mode": false, "max_landmark_faces": 16 } } },
"retouch": { "layers": [ { "type": "skin_smooth", "face_ref": { "faceId": "9f3c…", "bboxNorm": [0.41, 0.22, 0.12, 0.18] }, "params": { } } ] }
```
- Tham chiếu hợp đồng: `SPEC-P13/contracts/sidecar.schema.json` (`$id` `https://literaw.app/schema/sidecar/3.json`, `$defs/face_ref`) và `SPEC-P02/contracts/params.schema.json` (`$id` `https://literaw.app/schema/params/2.json`, `params.ai.face`, `retouch`).
- `faceId` = 16 ký tự hex thường của `FaceId(u64)` (khớp pattern `^([0-9a-f]{16,32}|legacy:[0-9]+)$`); `bboxNorm` theo khung O (sau orientation, spec Q8).
- Sidecar **không** lưu landmark (chỉ `faceId` + hộp để ghép lại); landmark tái tạo từ cache/tính lại (xác định).
- Mask AI tham chiếu mặt (06_DATA_MODEL `ai.face_index`) → thay bằng `face_ref` (CHG-002: bỏ `face_index`; `migrate_v1_to_v2` đặt `faceId: "legacy:k"`, ghép theo `faceId` rồi IoU ≥ 0,5, không ghép được → `unbound`, không xoá).

## 5. Event
- Dùng `job://*` (F04). Không event riêng cho landmark. Khi `FaceSet` bị vô hiệu do xoay/lens: `dev://params-changed` đã có; UI gọi lại `ret_analyze_faces`.
