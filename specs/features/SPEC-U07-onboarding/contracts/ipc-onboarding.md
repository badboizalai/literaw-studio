# IPC & sự kiện — SPEC-U07

Kiểu sinh bởi tauri-specta từ Rust (DEC-012); bảng dưới là hợp đồng ngữ nghĩa. Lỗi theo `common.error.<code>` (DEC-011).

## 1. Command
| Command | Vào | Ra | Lỗi | Ghi chú |
|---|---|---|---|---|
| `onboarding_get_state` | – | `OnboardingState` (`onboarding-state.schema.json`) | `E_IO` → UI coi như chưa thiết lập nhưng **không** ghi đè | Mở rộng từ `{completedSteps[]}` (05_API_CONTRACTS §11), giữ trường cũ |
| `onboarding_set_state` | `OnboardingState` | `()` | `E_INVALID_ARG`, `E_IO` | Ghi nguyên tử (tmp + rename) vào `%APPDATA%\LiteRAW\onboarding.json` |
| `app_gpu_selftest` (**mới**) | `{budgetMs:u32}` (≤ 3000) | `{ok, tier?:'A'\|'B'\|'C', warp, backend, ms}` | `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` | Render compute shader nhỏ (1 MP, 3 pass) trên luồng nền; phân tier theo ms/MP với ngưỡng của P11; không present; chủ sở hữu core: Q-U07-04 |
| `samples_list` (**mới**) | – | `{id, file, bytes, hasFace, license, source}[]` | – | Đọc `resources/samples/manifest.json` |
| `samples_open` (**mới**) | `{id}` | `{path}` (bản sao trong `%LOCALAPPDATA%\LiteRAW\samples\`) | `E_IO`, `E_NOT_FOUND` | Sao chép lần đầu (idempotent, kiểm SHA-256), rồi UI gọi `lib_open_path` (U01) |
| `app_get_info` | – | `{gpu:{name,vendor,backend,vramMb,f16}, aiProviders, …}` | – | Có sẵn |
| `ai_get_runtime` | – | `{provider:'directml'\|'cpu', adapter, vramBudgetMb, loaded}` | – | Có sẵn (M02) |

## 2. Thời gian chờ
UI đặt timeout 5 000 ms cho `app_gpu_selftest` (REQ-U07-10); quá hạn → `verdict:'unknown'`, lời gọi core vẫn được hủy bằng `CancellationToken` (F04 `job_cancel` không áp dụng vì không phải job).

## 3. Sự kiện tour (nguồn)
| Sự kiện | Nguồn | Trạng thái |
|---|---|---|
| `lib://opened {imageId, sample?:bool}` | U02/U01 | cần thêm trường `sample` (đề xuất) |
| `dev://params-changed {origin?:'auto'\|'user'\|'preset'\|'undo'}` | P02 | cần trường `origin` (đề xuất; hoặc tour lắng nghe phản hồi `dev_auto_tone`) |
| `preset:amount-committed` | L01 (UI nội bộ) | đề xuất |
| `help:open-guide` | F05 | có |
| `compare:peek {active:true}` | U04 (UI nội bộ, phát khi giữ `\`) | đề xuất trong U04 T-U04-07 |
| `job://done {kind:'export'}` | P12 (DEC-030) | có |
Sự kiện "đề xuất" là phụ thuộc nhẹ: thiếu → bước có nút "Tiếp" thủ công thay vì tự chuyển (không chặn tour).
