# IPC & sự kiện — SPEC-U08

Kiểu sinh bởi tauri-specta từ Rust (DEC-012; `batch_types.rs`). Lỗi theo `common.error.<code>` (DEC-011). Tác vụ dài dùng khung job F04 và `job://*` với `kind` (DEC-030, DEC-049). Thay `batch_apply_params` / `batch_auto_group` của 05_API_CONTRACTS §10 (Q-U08-07).

## 1. Chép / dán / đồng bộ
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `batch_copy` | `{imageId, groups[]}` | `{groups[], paths:u32}` | `E_NOT_FOUND` | Lưu `SettingsClipboard` trong core (bộ nhớ); cập nhật `settings.batch.copy_groups_last` |
| `batch_paste` | `{targets[], groups?, liquifyConfirmed}` | `{jobId}` (1 ảnh: trả `SyncReport` đồng bộ) | `E_INVALID_ARG` (clipboard rỗng) | `kind:'batch.sync'` |
| `batch_sync` | `SyncRequest` | `{jobId, batchId}` | `E_INVALID_ARG` | `job://done{summary: SyncReport}` |
| `batch_undo` | `{batchId}` | `{jobId}` | `E_NOT_FOUND` | ảnh đã chỉnh tiếp → `skipped: edited_after_batch` |
| `batch_match` | `MatchRequest{reference, targets[], exposure, wb}` | `{jobId, batchId}` | `E_INVALID_ARG` (tham chiếu cháy > 40 %/không trung tính, `exposure=wb=false`) | `kind:'batch.match'` (FR-136, DEC-150); `job://done{summary: SyncReport}`, lý do skip `clipped/extreme/no_neutral`; hoàn tác bằng `batch_undo` |
| `batch_auto_sync_set` | `{enabled, primary?, targets[]?, groups[]?}` | `AutoSyncState` | `E_INVALID_ARG` | lan nền `kind:'batch.autosync'` (không vào hàng đợi hiển thị) |
| `batch_auto_sync_get` | – | `AutoSyncState` | – | |

## 2. Nhóm theo người (chỉ khi cờ `batch-face-group` + model `face_embed` ready)
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `face_consent_get` | `{folderId}` | `{granted:bool, at?}` | – | lưu trong `faces.db` (không trong settings) |
| `face_consent_set` | `{folderId, granted}` | `()` | – | `granted=false` → xóa dữ liệu thư mục |
| `face_group_run` | `{folderId, imageIds?[]}` | `{jobId}` | `E_MODEL_REQUIRED`, `E_CONSENT_REQUIRED` (**mới**) | `kind:'batch.face_group'`; `job://done{summary: FaceGroupingResult}` |
| `face_group_list` | `{folderId}` | `FaceGroupingResult` | – | |
| `face_group_edit` | `{folderId, edit: FaceGroupEdit}` | `FaceGroupingResult` | `E_NOT_FOUND` | lưu ràng buộc sửa tay |
| `face_crop_get` | `{groupId}` | Channel binary WebP 96 px | – | giải mã DPAPI trong core; không cache phía WebView |
| `face_data_delete` | `{folderId?}` (vắng = toàn bộ) | `{deleted:u32}` | – | ≤ 2 s; U02 gọi khi gỡ thư mục |

## 3. Hàng đợi
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `exp_queue_list` | – | `JobQueueState` | – | 05_API §10 |
| `exp_pause` | `{jobId}` | `()` | `E_NOT_FOUND`, `E_INVALID_STATE` | ≤ 2 s → `job://paused{jobId, reason:'user'}` |
| `exp_resume` | `{jobId}` | `()` | như trên | |
| `exp_queue_reorder` (**mới**) | `{jobId, position}` | `JobQueueState` | `E_INVALID_STATE` (chỉ `queued`) | |
| `exp_queue_retry_failed` (**mới**) | `{jobId}` | `{jobId}` (job mới) | – | chỉ ảnh lỗi |
| `exp_queue_discard` (**mới**) | `{jobId}` | `()` | – | bỏ job chưa xong sau crash (REQ-U08-23) |
| `job_cancel` / `exp_cancel` | `{jobId}` | `()` | – | F04/P12 |

Mở rộng P12 (đã áp CHG-008, REQ-P12-29/-30): `exp_start{…, paramsSnapshot?: Record<ImageId, ParamsJson>}` — U08 truyền bản chụp đã lưu khi tiếp tục sau crash. Sidecar: `meta.last_batch_id` + `apply_batch_patch`/`undo_batch` (REQ-P13-41/-42). Phím: `batch.autosync.toggle` (U01).

## 4. Sự kiện
| Sự kiện | Payload | Nguồn |
|---|---|---|
| `job://progress` | `{jobId, kind:'batch.sync'\|'batch.match'\|'batch.autosync'\|'batch.face_group'\|'export.batch', done, total, etaS, current?}` | F04 (≤ 10/s) |
| `job://done` / `failed` / `cancelled` | như F04 | F04 |
| `job://paused` | `{jobId, reason:'user'\|'disk'\|'permission'\|'conflict'}` | DEC-049 |
| `job://queue-changed` (**mới**) | `JobQueueState` | U08 — khi thêm/đổi thứ tự/đổi trạng thái |
| `batch://autosync-state` → **không tạo**; dùng `job://progress{kind:'batch.autosync'}` + `batch_auto_sync_get` | | DEC-030 |

## 5. Mã lỗi mới (cần key `common.error.*`)
`E_CONSENT_REQUIRED` → `common.error.consent_required`; `E_INVALID_STATE` → `common.error.invalid_state` (nếu F04 chưa có).
