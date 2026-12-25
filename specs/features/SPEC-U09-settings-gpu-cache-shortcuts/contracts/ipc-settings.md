# IPC & sự kiện — SPEC-U09

Kiểu sinh bởi tauri-specta từ Rust (DEC-012; `settings_types.rs`); command đăng ký ở `crates/literaw-app/src/ipc/mod.rs`. Lỗi theo `common.error.<code>` (DEC-011). Tác vụ dài dùng khung job F04, `job://*` với `kind` (DEC-030) — không tạo namespace `gpu://`/`settings://` mới ngoài `settings://changed` đã có. `Settings` giữ khóa snake_case như tệp JSON; DTO khác (`GpuAdapter`, `CacheStat`, `LoadReport`) camelCase như IPC đã merge. Không có số 64-bit trong kiểu IPC (DEC-162): dung lượng tính bằng MiB (`u32`).

## 1. Command
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `settings_get` | – | `Settings` | – | 05_API §3; giữ chữ ký `Settings` (CHG-009, chốt CHG-0053) |
| `settings_load_report` (**mới**) | – | `LoadReport?` | – | chỉ có giá trị ở lần gọi đầu sau khởi động (migrate/reset/corrupt/bản mới hơn) |
| `settings_set` | `{patch: Partial<Settings>}` | `Settings` | `E_INVALID_ARG{path}` (JSON Pointer) | merge patch, validate **toàn bộ patch trước khi áp** (sai một trường → không áp gì), ghi nguyên tử, phát `settings://changed{paths[]}` |
| `settings_reset` (**mới**) | `{section: string}` | `Settings` | `E_INVALID_ARG{path}` | `section` = khối gốc trong schema (vd `shortcuts`, `cache`, `performance`); đặt default cho khối, trừ trường chỉ đọc bên dưới |
| `gpu_list_adapters` (**mới**) | – | `GpuAdapter[]` | – | gồm dòng WARP (`id:"warp"`); ≤ 200 ms (cache kết quả) |
| `gpu_select` (**mới**) | `{adapterId:'auto'\|string, backend}` | `{jobId}` | `E_INVALID_ARG{path}` (id lạ, backend adapter không hỗ trợ, adapter bị chặn); `E_INVALID_STATE` (đang đổi) | job `kind:'gpu.switch'`; `job://done{summary:{ms, adapter}}`; `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` về qua `job://failed` **sau khi** đã rollback |
| `app_gpu_selftest` | `{budgetMs}` | xem SPEC-U07 | | "Kiểm tra lại GPU"; U07 hiện thực, U09 chỉ gọi khi đã có |
| `cache_stats` (**mới**) | – | `CacheStat[]` | – | ước tính ngay; quét thực xong → `job://done{kind:'cache.scan'}`, UI gọi lại |
| `app_clear_cache` | `{kind:'thumbs'\|'ai'\|'temp'\|'all'}` | `{jobId}` | – | job `kind:'cache.clear'`, summary `{freedBytes}` |
| `paths_move` (**mới**) | `{dir: MovableDir, dest: string, mode:'move'\|'start_fresh'}` | `{jobId}` | `E_PERMISSION`, `E_EXPORT_DISK` (thiếu chỗ), `E_INVALID_ARG{path:'dest'}` (đích không tuyệt đối, trùng/nằm trong nguồn hoặc ngược lại, thư mục đích không rỗng) | `dir ∈ cache\|models\|presets`; `kind:'paths.move'`; hủy bằng `job_cancel` |

Phím tắt **không có command**: xử lý thuần ở UI qua `ShortcutRegistry` U01, lưu qua `settings_set{shortcuts}`.

**Trường chỉ đọc với `settings_set`/`settings_reset`** (trả `E_INVALID_ARG{path}`): `/schema_version`; `/gpu/*` (chỉ đổi qua `gpu_select`); `/paths/{cache_dir,models_dir,presets_dir}` (chỉ đổi qua `paths_move`); `/paths/logs_dir` (khóa ở 1.0 — Q-F06-08). "Đặt lại mục này" của Hiệu năng & GPU = `settings_reset{performance}` + `gpu_select{auto, dx12}` nếu đang khác.

## 2. Sự kiện
| Sự kiện | Payload | Ghi chú |
|---|---|---|
| `settings://changed` | `{paths: string[]}` (JSON Pointer) | đã merge (`ipc/events.rs`); chủ sở hữu khối lọc theo `paths` |
| `job://progress\|done\|failed\|cancelled` | `kind ∈ {gpu.switch, cache.scan, cache.clear, paths.move}` | F04 REQ-F04-21, đã có trong `JobKind` |
| `dev://degraded` | `{sessionId, reason:'gpu_switch'}` | đã có trong `DegradeReason`; phát cho từng session đang mở, banner U01 (`common.shell.degraded.gpu_switch`) |

## 3. Thứ tự đổi GPU (`gpu.switch`)
1. Ghi `gpu.pending_switch{at_unix, prev_adapter, prev_backend, failed_starts: 0}`; `gpu.adapter`/`backend` **chưa** đổi.
2. Flush sidecar mọi session.
3. Ngừng nhận việc GPU mới; việc đang xuất đi theo đường device-lost của P11 (REQ-P11-21: ảnh dở chạy lại). Không phát `job://paused` (F04 không có lý do `gpu_switch`).
4. Drop + tạo `GpuContext` mới.
5. P11 tính lại `MemoryBudget`; M02 đổi adapter nếu `ai.adapter = follow_pipeline` (REQ-M02-25).
6. Render lại session đang mở.
7. Ghi `gpu.adapter`/`backend` mới, nhận việc GPU trở lại. `pending_switch` **giữ** tới khi một lần khởi động sau đó chạy ổn định.

Quá 5 s hoặc lỗi ở bước 4–6 → làm lại 4–6 với adapter cũ, xóa `pending_switch`, rồi mới phát `job://failed`.

**Khi khởi động** mà còn `pending_switch`:
- `gpu.adapter`/`backend` = `prev_*` (chết giữa lúc đổi, chưa kịp ghi) → xóa cờ, chạy adapter cũ.
- `failed_starts ≥ 2` → đặt `adapter = auto`, `backend = dx12`, xóa cờ, hiện `common.safe_mode.gpu_reverted`.
- Còn lại → `failed_starts += 1` (ghi trước khi khởi tạo GPU); chạy đủ 60 s hoặc thoát sạch → xóa cờ.

Cơ chế này độc lập với safe mode F06 (≥ 3 crash/10 phút, tắt GPU); nếu DX12 cũng hỏng thì safe mode F06 xử lý.
