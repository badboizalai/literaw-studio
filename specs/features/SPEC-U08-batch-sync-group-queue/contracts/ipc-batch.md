# IPC & sự kiện — SPEC-U08

Status: Approved (CHG-0065). Kiểu sinh bởi tauri-specta từ Rust (DEC-012; `batch_types.rs`), camelCase. Lỗi theo `common.error.<code>` (DEC-011). Tác vụ dài dùng khung job F04 và `job://*` với `kind` (DEC-030, DEC-049). Command đặt ở `crates/literaw-app/src/commands/{batch,queue}.rs`, bọc `ipc_guard`.

Giới hạn F04: request/response ≤ 64 KB, event ≤ 16 KB. Vì vậy tối đa 1 500 ảnh đích mỗi lệnh (`MAX_TARGETS`), báo cáo cắt danh sách ở 100 dòng nhưng giữ đủ số đếm, và bản chụp tham số của hàng đợi **không** đi qua IPC (§3).

## 1. Chép / dán / đồng bộ
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `batch_copy` | `{imageId, groups[]}` | `CopyResult` | `E_NOT_FOUND`, `E_INVALID_ARG` (`groups` rỗng) | Lưu `SettingsClipboard` trong core (bộ nhớ); cập nhật `settings.batch.copy_groups_last` |
| `batch_paste` | `PasteRequest` | `BatchStarted` | `E_INVALID_ARG` (clipboard rỗng, > 1 500 ảnh) | `kind:'batch.sync'`, kể cả khi chỉ có 1 ảnh |
| `batch_sync` | `SyncRequest` | `BatchStarted` | `E_INVALID_ARG`, `E_NOT_FOUND` | `job://done{summary: SyncReport}` |
| `batch_undo` | `{batchId}` | `BatchStarted` | `E_NOT_FOUND` (lô không thuộc phiên này) | `kind:'batch.sync'`; ảnh đã chỉnh tiếp → `skipped: edited_after_batch` |
| `batch_match` | `MatchRequest` | `BatchStarted` | `E_INVALID_ARG` (`exposure = wb = false`, > 1 500 ảnh) | `kind:'batch.match'` (FR-136, DEC-150). Tham chiếu cháy > 40 % hoặc không trung tính ⇒ `job://failed{E_INVALID_ARG}`, chưa ghi ảnh nào. Hoàn tác bằng `batch_undo` |
| `batch_auto_sync_set` | `{enabled, primary?, targets[]?, groups[]?}` | `AutoSyncState` | `E_INVALID_ARG` | lan nền `kind:'batch.autosync'` (không hiện trong hàng đợi) |
| `batch_auto_sync_get` | – | `AutoSyncState` | – | |

`retouchScale` nhận 0.0–1.5, mặc định 1.0; ngoài khoảng ⇒ `E_INVALID_ARG{path:"retouchScale"}`. Kết quả lô dùng `no_face` khi không có mặt hợp lệ, `face_analysis_unavailable` khi không chạy được phân tích mặt, và `blemish_unsupported` khi không thể tạo điểm vá đích (CHG-0109). Các nhóm khác vẫn áp. `liquify` chưa hiện thực (trước T-U08-18) hoặc `liquifyConfirmed = false` ⇒ `E_INVALID_ARG{path:"groups"}`.

## 2. Nhóm theo người — hoãn v1.x (CHG-0065)
Các command dưới đây **không đăng ký** ở v1; U02 không gọi `face_data_delete` khi cờ `batch-face-group` tắt (AC-U02-25).

| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `face_consent_get` | `{folderId}` | `{granted:bool, at?}` | – | lưu trong `faces.db` (không trong settings) |
| `face_consent_set` | `{folderId, granted}` | `()` | – | `granted=false` → xóa dữ liệu thư mục |
| `face_group_run` | `{folderId, imageIds?[]}` | `{jobId}` | `E_MODEL_REQUIRED`, `E_CONSENT_REQUIRED` | `kind:'batch.face_group'`; đọc kết quả bằng `face_group_list` |
| `face_group_list` | `{folderId}` | `FaceGroupingResult` | – | |
| `face_group_edit` | `{folderId, edit: FaceGroupEdit}` | `FaceGroupingResult` | `E_NOT_FOUND` | lưu ràng buộc sửa tay |
| `face_crop_get` | `{groupId}` | Channel binary WebP 96 px | – | giải mã DPAPI trong core; không cache phía WebView |
| `face_data_delete` | `{folderId?}` (vắng = toàn bộ) | `{deleted:u32}` | – | ≤ 2 s; U02 gọi khi gỡ thư mục |

## 3. Hàng đợi
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `exp_queue_list` | – | `JobQueueState` | – | gồm job đã xong của phiên và `errors[]` (≤ 500 mỗi lần trả) |
| `exp_pause` | `{jobId}` | `()` | `E_NOT_FOUND`, `E_INVALID_STATE` | chỉ `export.batch`; ≤ 2 s → `job://paused{jobId, reason:'user'}` |
| `exp_resume` | `{jobId}` | `()` | như trên | cũng dùng để tiếp tục job còn lại sau crash |
| `exp_queue_reorder` | `{jobId, position}` | `JobQueueState` | `E_INVALID_STATE` (chỉ `queued`) | `position` đếm từ 0 |
| `exp_queue_retry_failed` | `{jobId}` | `{jobId}` (job mới) | `E_NOT_FOUND`, `E_INVALID_STATE` | chỉ ảnh lỗi, giữ `seq` cũ |
| `exp_queue_discard` | `{jobId}` | `()` | `E_NOT_FOUND`, `E_INVALID_STATE` (đang chạy) | bỏ job chưa xong sau crash (REQ-U08-23) hoặc dọn job đã xong |
| `job_cancel` / `exp_cancel` | `{jobId}` | `()` | – | F04/P12 |

`JobQueue` gọi lõi job P12 trong cùng tiến trình với danh sách `(seq, imageId, params)`; đây là hành vi `paramsSnapshot` của REQ-P12-29 mà không truyền bản chụp qua WebView (800 ảnh vượt 64 KB).

## 4. Sự kiện
| Sự kiện | Payload | Nguồn |
|---|---|---|
| `job://progress` | `{jobId, kind:'batch.sync'\|'batch.match'\|'batch.autosync'\|'export.batch', done, total, etaS, current?}` | F04 (≤ 10/s) |
| `job://done` / `failed` / `cancelled` | như F04 | F04 |
| `job://paused` | `{jobId, reason:'user'\|'disk'\|'permission'\|'conflict'}` | DEC-049 |
| `job://queue-changed` | `JobQueueState` với `errors` rỗng (event ≤ 16 KB); UI lấy lỗi bằng `exp_queue_list` | F04, phát khi thêm/đổi thứ tự/đổi trạng thái |

Không tạo `batch://…` (DEC-030): trạng thái tự đồng bộ đọc bằng `job://progress{kind:'batch.autosync'}` và `batch_auto_sync_get`.

## 5. Mã lỗi
Không thêm mã mới: `E_CONSENT_REQUIRED` và `E_INVALID_STATE` đã có trong F04 `error-codes.json` và `locales/*.json`.
