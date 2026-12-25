# IPC & sự kiện — SPEC-U07

Kiểu sinh bởi tauri-specta từ Rust (DEC-012), DTO camelCase, không có số 64-bit (DEC-162); bảng dưới là hợp đồng ngữ nghĩa. Lỗi chỉ dùng mã có trong `ErrorCode` của F04, chuỗi theo `common.error.<code>` (DEC-011, DEC-154). U07 sở hữu năm command mới (DEC-104, CHG-0067).

## 1. Command
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `onboarding_get_state` (**mới**) | – | `OnboardingState` (`onboarding-state.schema.json`) | `E_PERMISSION`, `E_UNKNOWN` | Chưa có tệp → state mặc định (`setupVersion: null`). JSON hỏng → đổi tên `.corrupt-<ts>`, log `warn`, trả mặc định. Lỗi đọc → UI vào app bình thường, không hiện wizard, không ghi đè |
| `onboarding_set_state` (**mới**) | `{state: OnboardingState}` | – | `E_INVALID_ARG`, `E_PERMISSION`, `E_UNKNOWN` | Ghi nguyên tử (tmp + rename) vào `%APPDATA%\LiteRAW\onboarding.json` |
| `app_gpu_selftest` (**mới**) | `{budgetMs: u32}` (≤ 3 000) | `{tier: 'A'\|'B'\|'C', warp, backend: 'dx12'\|'vulkan'\|'warp', adapterName, ms}` | `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` | Compute shader 1 MP × 3 pass trên luồng nền, không present, dùng adapter theo `settings.gpu`. `tier` từ cùng hàm NFR-025 với `gpu_list_adapters` (T-U09-05); `ms` chỉ là số đo |
| `samples_list` (**mới**) | – | `{id, file, bytes: u32, hasFace, license, source}[]` | – | Đọc `resources/samples/manifest.json`; rỗng → UI ẩn tour |
| `samples_open` (**mới**) | `{id}` | `{path}` (bản sao trong `%LOCALAPPDATA%\LiteRAW\samples\`) | `E_NOT_FOUND`, `E_PERMISSION`, `E_EXPORT_DISK` (thiếu chỗ), `E_UNKNOWN` | Sao chép lần đầu (idempotent, kiểm SHA-256, tmp + rename), rồi UI gọi `lib_open_path` |
| `ai_get_runtime` | – | `AiRuntimeDto` | – | Có sẵn (M02). `initialized: false` hoặc `provider: null` → `ai: 'unknown'` |
| `app_get_state` | – | `AppState` | – | Có sẵn (F04); đọc `safeMode` |
| `settings_set` | `{patch}` | `Settings` | `E_INVALID_ARG{path}` | T-U09-02; một patch `{ui:{level}, context:{suggested_profiles}}`. `locale` ghi qua `setLocale` (F05) |

Không dùng `app_get_info.gpu` để phân loại: trường này còn là `null` cho tới khi host tạo adapter, nên sẽ báo nhầm "CPU".

## 2. Thời gian chờ
Core kiểm hạn giữa các pass và trả `E_TIMEOUT` khi quá 5 s. UI cũng đặt hẹn 5 000 ms (REQ-U07-10), quá hạn → `verdict: 'unknown'` và bỏ qua kết quả tới muộn. Không có lệnh hủy: việc đã gửi cho GPU không hủy được.

## 3. Tín hiệu tour và coach mark
Một bộ chuyển của U07 (`ui/src/lib/onboarding/signals.svelte.ts`) đổi các nguồn **đã có** thành tên tín hiệu dưới đây. Không spec nào phải thêm sự kiện.

| Tín hiệu | Nguồn | Trạng thái nguồn |
|---|---|---|
| `sample:opened` | `openSample()` của U07 (`samples_open` → `lib_open_path`) thành công | U07 |
| `dev://params-changed {source}` | F04 `DevParamsChanged`, `source ∈ ui\|undo\|redo\|preset\|auto\|snapshot\|reset` | đã merge |
| `ui:adjusted {helpKey}` | `params-changed{source:'ui'}` sau khi con trỏ/phím tác động lên phần tử có `data-help-key`; phát **một lần cho mỗi `helpKey`** | U07 |
| `help:open-guide {anchor, sourceKey}` | `CustomEvent` trên `window` (F05/U05) | đã merge |
| `compare:peek` | `compareStore.get(imageId).peek` chuyển sang `true` (U04) | đã merge |
| `export:done` | `job://done` có `jobId` đã thấy ở `job://progress{kind: 'export.single'\|'export.batch'}` (`job://done` không mang `kind`) | F04 đã merge; job xuất T-P12-11 |
| `module:shown {module}` | `select(module)` của `AppShell` | đã merge |

Phát ra: `onboarding_finished` (`CustomEvent` trên `window`, không payload) khi wizard đóng do hoàn tất hoặc bỏ qua; D06 dùng để mở hộp thoại đồng ý (DEC-144).

## 4. Coach mark
| ID | Kích hoạt | Mục tiêu |
|---|---|---|
| `cm01` | `module:shown {module: 'edit'}` | bộ chọn chế độ (T-U01-05) |
| `cm02` | `ui:adjusted` lần 1 | control vừa chỉnh |
| `cm03` | `ui:adjusted` lần 4 (nhiều hơn 3 control khác nhau) | – |
| `cm04` | `module:shown {module: 'retouch'}` | `retouch.skin.smooth_natural` |
| `cm05` | bảng Mask xuất hiện (`[data-help-key^="edit.mask."]`, M01) | `edit.mask.subject` |
| `cm06` | `module:shown {module: 'export'}` | `export.preset.web` |
| `cm07` | sau 5 phút dùng | – |

Có mục tiêu mà phần tử không có trong DOM → không hiện và không tính là đã thấy.
