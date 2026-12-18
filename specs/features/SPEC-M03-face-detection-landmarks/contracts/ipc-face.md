# IPC, graph node, sidecar — SPEC-M03

## 1. Command
| Command | Input | Output | Lỗi |
|---|---|---|---|
| `ret_analyze_faces` | `{sessionId, groupMode?: boolean}` | `{faces:[{faceId:string /*hex u64*/, bbox:{x,y,w,h} /*chuẩn hóa*/, confidence, landmarksCount: 0\|478, sizeClass:'large'\|'medium'\|'small'\|'tiny', quality:{tooSmall, profile, occludedPartial, lowLight, cutByFrame}}], rejectedCount, fromCache:boolean, ms}` | `E_MODEL_REQUIRED`, `E_MODEL_INTEGRITY`, `E_AI_FAILED`, `E_CANCELLED` |
| `ret_face_landmarks_stream` | `{sessionId, faceIds:string[]}` | `{channelId}` — dữ liệu qua kênh nhị phân §2 | `E_NOT_FOUND` |
- `ret_analyze_faces` dài (> 100 ms khi chưa cache) → theo REQ-F04-10: trả `{jobId}` nếu không có cache; `job://done.summary` chứa payload trên. Có cache → trả trực tiếp (≤ 5 ms).
- `E_NO_FACE` **không** trả ở `ret_analyze_faces` (mảng rỗng là kết quả hợp lệ); chỉ trả ở command cần mặt (`ret_apply_auto`, `ret_liquify_set`…).
- JSON ≤ 16 KB: 64 mặt × ~200 byte ≈ 13 KB (giới hạn `max_landmark_faces` = 64).

## 2. Kênh nhị phân `LANDMARKS` (SPEC-F04 binary-frames)
```
header: magic "LRAW", version u16=1, kind u16=LANDMARKS(đăng ký mới trong F04 binary-frames), sessionId u64, paramsVersion u32 (không dùng = 0), count u16
per face: faceId u64, n u16 (=478), pad u16, then n × (x f32, y f32, z f32) chuẩn hóa analysis space
```
- Chỉ phục vụ overlay FR-104; không ghi ra đĩa từ UI; UI giải phóng khi đóng overlay.

## 3. Graph node (CHG-001, REQ-P02-23…32 — spec Q6)
| Node | Kind | Inputs | Sections hash | Cache | Ghi chú |
|---|---|---|---|---|---|
| `A01` AnalysisImage | Mixed | source pyramid | `geometry.orientation`, `lens.profile` (chỉ id/profile, không slider %) | Normal | độc lập tham số sáng tạo |
| `A02` FaceAnalysis | Ai | A01 | `ai.face` (group_mode, thresholds) | High (+ AiResultCache đĩa) | output `FaceSet` |
- N14/N15 thêm input `A02` (qua M04 `A03`/`A04`). `PathToNodeMap`: `/ai/face/*` → A02.

## 4. Sidecar (CHG-002, REQ-P13-27…32 — spec Q7)
```json
"params": { "ai": { "face": { "group_mode": false, "max_landmark_faces": 16 } } },
"retouch": { "layers": [ { "type": "skin_smooth", "face_ref": { "faceId": "9f3c…", "bboxNorm": [0.41, 0.22, 0.12, 0.18] }, "params": { } } ] }
```
- Tham chiếu hợp đồng: `SPEC-P13/contracts/sidecar.schema.json` (`$id` `https://literaw.app/schema/sidecar/3.json`, `$defs/face_ref`) và `SPEC-P02/contracts/params.schema.json` (`$id` `https://literaw.app/schema/params/2.json`, `params.ai.face`, `retouch`).
- Sidecar **không** lưu landmark (chỉ `faceId` + hộp để ghép lại); landmark tái tạo từ cache/tính lại (xác định).
- Mask AI tham chiếu mặt (06_DATA_MODEL `ai.face_index`) → thay bằng `face_ref` (CHG-002: bỏ `face_index`; `migrate_v1_to_v2` đặt `faceId: "legacy:k"`, ghép theo `faceId` rồi IoU ≥ 0,5, không ghép được → `unbound`, không xoá).

## 5. Event
- Dùng `job://*` (F04). Không event riêng cho landmark. Khi `FaceSet` bị vô hiệu do xoay/lens: `dev://params-changed` đã có; UI gọi lại `ret_analyze_faces`.
