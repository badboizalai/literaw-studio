# Danh mục sự kiện (events) — SPEC-F04

Mọi event SHALL: (1) khai báo là struct `#[derive(Serialize, Deserialize, Type, tauri_specta::Event)]` kèm `#[tauri_specta(event_name = "<nhóm>://<tên>")]` tường minh (xác nhận ở spike T-F04-01, Q-F04-04 đã đóng, CHG-010); (2) payload ≤ 16 KB; (3) event theo session mang `sessionId` + `version` (REQ-F04-07); (4) event job tuân thủ terminal guarantee (REQ-F04-10). Tên dạng `<nhóm>://<tên>` theo `05_API_CONTRACTS` giữ nguyên.

| Event | Payload (camelCase) | Tần suất tối đa | Chủ sở hữu spec |
|---|---|---|---|
| `job://progress` | `{jobId, kind, done, total, etaS?, current?}` | 10/s/job | F04 (khung), D/U spec dùng |
| `job://done` | `{jobId, summary}` | 1/job | F04 |
| `job://failed` | `{jobId, error: IpcError, imageId?}` | 1/job | F04 |
| `job://cancelled` | `{jobId}` | 1/job | F04 |
| `job://paused` | `{jobId, reason:'user'\|'disk'\|'permission'\|'conflict'}` | theo thao tác | F04 (khung); U08 phát (REQ-F04-21) |
| `job://queue-changed` | `JobQueueState` | theo thao tác (coalesce) | F04 (khung); U08 sở hữu payload |
| `settings://changed` | `{paths: string[]}` (JSON Pointer; không gửi toàn bộ settings; CHG-009) | theo thao tác | F05 (locale), U09 |
| `app://locale-changed` | `{locale}` | theo thao tác | F05 |
| `app://crash-pending` | `{count, lastAt}` | 1 lần khi khởi động | F06 |
| `dev://params-changed` | `{sessionId, version, source}` | theo patch (đã coalesce) | P02 |
| `dev://render-state` | `{sessionId, state:'loading'\|'idle'\|'rendering'\|'refining', ms, outOfBounds?: boolean}` (CHG-0059: thiếu ⇒ `false`; `true` khi lần render `settled` gần nhất có điểm lấy mẫu N17 ngoài ảnh nguồn đã kẹp biên) | 30/s | P02 |
| `dev://open-failed` | `{sessionId, error: IpcError}` (CHG-0038) | 1 lần mỗi lần mở lỗi | P11 |
| `dev://degraded` | `{sessionId, reason: 'gpu_lost'\|'cpu_fallback'\|'low_memory'\|'gpu_switch'\|'lut_missing'\|'ai_unavailable', path?: string}` (CHG-0048: `path` chỉ là JSON Pointer của params, không bao giờ là đường dẫn OS) | theo sự cố | P02 |
| `dev://sidecar-state` | `{sessionId, state:'saved'\|'saving'\|'unsaved'\|'readonly', reason?, savedAt?}` | ≤ 2/s | P13 |
| `dev://history-changed` | `{sessionId, head, count, canUndo, canRedo}` | theo thao tác | P13 |
| `dev://preview-frame` | `{sessionId, gen, slot, w, h, version, level, final, variant:'after'\|'before', roi?:{x,y,w,h}}` (CHG-0044: thiếu `variant` ⇒ `after`; `roi` = vùng khung V, px L0, vắng ⇒ toàn ảnh; `gen` là một bộ đếm đơn điệu mỗi phiên, chung cho hai `variant`; bên nhận chỉ bỏ khung có `gen` nhỏ hơn `gen` cuối của cùng `variant`) | 60/s | F02/P11 |
| `dev://mask-state` | `{sessionId, version, maskId, state:'ok'\|'ai_pending'\|'ai_unavailable', strokeBytes, budgetWarn: boolean}` (CHG-0083; ≤ 4 KB) | theo thao tác | M01 |
| `lib://scan-progress`, `lib://changed`, `lib://thumb-ready` | xem 05_API_CONTRACTS §4 | — | U02 |
| `ai://*`, `ret://metrics` | xem 05_API_CONTRACTS §6–9 | — | M02, R06 |
