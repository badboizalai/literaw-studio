# IPC & sự kiện — SPEC-U09

Kiểu sinh bởi tauri-specta từ Rust (DEC-012; `settings_types.rs`). Lỗi theo `common.error.<code>` (DEC-011). Tác vụ dài dùng khung job F04, `job://*` với `kind` (DEC-030) — không tạo namespace `gpu://`/`settings://` mới ngoài `settings://changed` đã có.

## 1. Command
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `settings_get` | – | `Settings` | – | 05_API §3; giữ chữ ký (CHG-009 phương án đề xuất, chờ Tech Lead xác nhận) |
| `settings_load_report` (**mới**) | – | `LoadReport?` | – | chỉ có giá trị lần đầu sau khởi động (migrate/reset/corrupt) |
| `settings_set` | `{patch: Partial<Settings>}` | `Settings` | `E_INVALID_ARG` (kèm `pointer`) | merge patch, validate, ghi nguyên tử, phát `settings://changed{paths[]}` |
| `settings_reset` (**mới**) | `{section: string}` | `Settings` | `E_INVALID_ARG` | đặt default cho khối (vd `shortcuts`, `gpu`) |
| `gpu_list_adapters` (**mới**) | – | `AdapterInfo[]` | – | gồm WARP; ≤ 200 ms (cache kết quả DXGI) |
| `gpu_select` (**mới**) | `{adapterId:'auto'\|string, backend}` | `{jobId}` | `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` | job `kind:'gpu.switch'`; `job://done{summary:{ms, adapter}}`; lỗi → rollback trước khi `job://failed` |
| `app_gpu_selftest` | `{budgetMs}` | xem SPEC-U07 | | "Kiểm tra lại" |
| `cache_stats` (**mới**) | – | `CacheStat[]` | – | ước tính ngay; quét thực xong → `job://done{kind:'cache.scan'}` |
| `app_clear_cache` | `{kind:'thumbs'\|'ai'\|'temp'\|'all'}` | `{jobId}` | – | 05_API §3 đổi thành job (`kind:'cache.clear'`, summary `{freedBytes}`); thêm `'temp'` |
| `paths_move` (**mới**) | `{dir: MovableDir, dest: string, mode:'move'\|'start_fresh'}` | `{jobId}` | `E_PERMISSION`, `E_EXPORT_DISK` (thiếu chỗ), `E_INVALID_ARG` (đích nằm trong nguồn) | `kind:'paths.move'`; hủy bằng `job_cancel` |
| `shortcuts_validate` | – | – | – | **không có command**: phím tắt xử lý thuần ở UI, lưu qua `settings_set{shortcuts}` |

## 2. Sự kiện
| Sự kiện | Payload | Ghi chú |
|---|---|---|
| `settings://changed` | `{paths: string[]}` (JSON Pointer) | đã có (05_API §3); thêm `paths` để chủ sở hữu lọc |
| `job://progress\|done\|failed\|cancelled` | `kind ∈ {gpu.switch, cache.scan, cache.clear, paths.move}` | F04, DEC-030 |
| `dev://degraded` | `{reason:'gpu_switch'}` (**mới giá trị**) | hiển thị banner trong lúc đổi GPU (U01) |

## 3. Thứ tự đổi GPU (`gpu.switch`)
1. Ghi `gpu.pending_switch` → 2. flush sidecar → 3. tạm dừng hàng đợi U08 (`job://paused{reason:'gpu_switch'}`) → 4. drop + tạo `GpuContext` mới (đường device-lost P11) → 5. P11 tính `MemoryBudget`; M02 tải lại nếu `ai.adapter = follow_pipeline` → 6. render lại session → 7. xóa `pending_switch`, tiếp tục hàng đợi. Quá 5 s hoặc lỗi ở 4–6 → làm lại 4–6 với adapter cũ.
