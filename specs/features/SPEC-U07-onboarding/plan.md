---
id: PLAN-U07
spec: SPEC-U07
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-U07

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Không mạng; không gửi thể loại/GPU; log không đường dẫn; tải model AI chỉ khi người dùng chủ động ở Cài đặt. |
| 2 Không phá hủy | Đạt | Tour dùng bản sao ảnh mẫu trong thư mục dữ liệu; chỉnh sửa qua sidecar như ảnh thường. |
| 3 Hiệu năng | Đạt (cần đo) | Chunk lười; self-test ≤ 2 s trên luồng nền; khởi động không tăng > 5 ms. |
| 5 i18n | Đạt | Mọi chuỗi qua key; đổi ngôn ngữ tại chỗ trong wizard. |
| 6 Dễ dùng | Đạt | ≤ 4 quyết định, mặc định chọn sẵn, bỏ qua ≤ 2 bấm, mở lại được. |
| 9 License | Đạt (cần Legal) | Ảnh mẫu CC0 + nguồn; CI kiểm `LICENSE`. |
| 11 A11y | Đạt | Dialog modal chuẩn, radio/checkbox group, tour không modal, giảm chuyển động. |
| 12.1 Không crash | Đạt | Self-test timeout/lỗi → "Không xác định"; state đọc lỗi → không ghi đè. |
| 13 SDD | Đạt | Schema/tour/mapping trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/onboarding/                 # chunk lười: import() khi cần
  index.ts                             # bootOnboarding(): đọc state → quyết định wizard/banner/không
  state.svelte.ts                      # OnboardingState store + ghi nguyên tử 1 lần
  wizard/{SetupWizard.svelte,steps.ts,LanguageStep.svelte,GenreStep.svelte,GpuStep.svelte,LevelStep.svelte,DoneStep.svelte}
  gpu/classify.ts                      # ClassifyGpu thuần
  genre/mapping.ts                     # hợp nhất genre-mapping.json
  tour/{GuidedTour.svelte,Spotlight.svelte,tourEngine.ts,tour.json}
  coach/{CoachMark.svelte,scheduler.ts,coachmarks.ts}
  Launcher.svelte                      # "Xem lại hướng dẫn nhanh"
crates/literaw-app/src/commands/onboarding.rs   # onboarding_get/set_state, samples_*
crates/literaw-gpu/src/selftest.rs              # app_gpu_selftest (chủ sở hữu theo Q-U07-04)
resources/samples/{manifest.json,LICENSE,*.RAF|*.CR3|*.NEF|*.ARW|*.DNG}
```
### 2.2 Khởi động
Shell U01 sau `ready` gọi `bootOnboarding()` (import động chỉ khi `onboarding_get_state().setupVersion == null` hoặc có coach mark bật — coach scheduler là module nhỏ riêng ≤ 3 KB, nạp sau idle). Nếu có `app://open-paths` lần đầu → banner thay wizard.
### 2.3 Wizard
Registry bước sắp theo `order`; mỗi bước giữ `OnboardingDraft`; "Tiếp" là nút mặc định (Enter). Bước GPU khởi chạy self-test **ngay khi wizard mở** (song song bước 1–2) để khi tới bước 3 thường đã có kết quả → giảm thời gian hệ thống. Kết thúc → `applyDraft()`: `setLocale` (đã áp ở bước 1), `settings_set` cho `ui.level` và `context.suggestedProfiles`, `onboarding_set_state` một lần.
### 2.4 Tour
`tourEngine` (thuần, test được): danh sách bước → lọc `requires` (feature flags từ `app_get_info.features`, `hasFace` từ M03 khi ảnh mở, model state M02) → với mỗi bước: điều hướng module, chờ phần tử `[data-help-key=…]` xuất hiện (MutationObserver, timeout 3 s → hiện nút "Tiếp" thủ công), đăng ký listener `completeOn` (Tauri `listen` hoặc bus nội bộ), tự chuyển. `Spotlight` vẽ bằng 4 hình chữ nhật phủ quanh mục tiêu (không dùng `clip-path` để mục tiêu vẫn nhận chuột), vị trí lời nhắc bằng Floating UI (dùng chung F05) với ràng buộc không giao mục tiêu.
### 2.5 Coach mark
`scheduler.ts` thuần với đồng hồ tiêm; lắng nghe sự kiện trigger qua bus; kiểm `dragging` (U03 phát `ui:drag-start/end`), `tourActive`, `dialogOpen` (U01 dialog host).
### 2.6 GPU self-test
Core: compute shader 1 MP × 3 pass (blur + LUT + tone) giống tải P11 thực; đo thời gian GPU (timestamp query nếu có, else CPU wall); ánh xạ ms/MP → tier theo bảng ngưỡng P11; WARP nhận diện qua adapter info. Không tạo cửa sổ/present.

## 3. Contracts
- `contracts/onboarding_types.ts`, `onboarding-state.schema.json`, `genre-mapping.json`, `tour.json`, `ipc-onboarding.md`.
- IPC mới: `app_gpu_selftest`, `samples_list`, `samples_open`; mở rộng payload `onboarding_*` (Q-U07-04) — đề xuất cập nhật 05_API_CONTRACTS qua CHG.
- Sự kiện đề xuất cho spec khác (`ipc-onboarding.md` §3) — phụ thuộc mềm.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest) | boot quyết định, bỏ qua, ngôn ngữ, mapping thể loại, phân loại GPU, timeout, level, tour engine (lọc requires, chuyển bước), scheduler coach, i18n/lint, ảnh mẫu manifest | TC-UNIT-ONB-001…011 |
| Integration (Rust) | `app_gpu_selftest` trên GPU thật/WARP; state ghi nguyên tử; `samples_open` idempotent | TC-INT-ONB-001 |
| E2E (Playwright + tauri-driver, Windows) | lần đầu, mở kèm tệp, đổi ngôn ngữ, launcher, tour đầy đủ, bố cục 1366×768/200 %, NVDA, offline/proxy | TC-E2E-020, TC-E2E-ONB-001…008, TC-E2E-012, TC-E2E-014, TC-E2E-016, TC-E2E-021 |
| Perf | thời gian hệ thống wizard, ảnh hưởng khởi động | TC-PERF-ONB-001, TC-PERF-ONB-002 |
| Usability | n ≥ 5 người mới: wizard ≤ 60 s, tour ≤ 3 phút | TC-E2E-ONB-002, TC-E2E-ONB-005 |

## 5. Rollout
- S7: wizard + state + GPU self-test + launcher (không phụ thuộc module tính năng).
- S8: tour + coach mark khi U02–U06, L01, R01, P12 đã Done; bước thiếu tự bỏ qua.
- Người dùng bản beta cũ (không có `onboarding.json`) sẽ thấy wizard một lần — chấp nhận; `reprompt` mặc định tắt (Q-U07-08).

## 6. Rủi ro
- Self-test treo driver cũ → timeout + hủy; chạy sau khi UI đã hiển thị bước 1 để không tăng thời gian chờ.
- Tour giòn khi UI đổi `data-help-key` → tour.json chỉ tham chiếu tool-leaf; lint kiểm key tồn tại (`GUIDE-TRY`-tương tự: `ONB-TOUR-KEY` trong test T-U07-07).
- Coach mark gây phiền → giới hạn tần suất, tắt một chạm, không hiện khi bận.
