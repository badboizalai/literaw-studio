---
id: PLAN-U07
spec: SPEC-U07
status: Approved
version: 0.2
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
| 9 License | Đạt có điều kiện | Ảnh mẫu CC0 + nguồn + model release khi có người; CI kiểm manifest; chưa đủ giấy tờ thì không đóng gói (T-U07-12). |
| 11 A11y | Đạt | Dialog modal chuẩn, radio/checkbox group, tour không modal, giảm chuyển động. |
| 12.1 Không crash | Đạt | Self-test timeout/lỗi → "Không xác định"; state đọc lỗi → không ghi đè. |
| 13 SDD | Đạt | Schema/tour/mapping trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/onboarding/                 # chunk lười: import() khi cần
  index.ts                             # bootOnboarding(): đọc state → wizard / thanh mời / không gì
  state.svelte.ts                      # OnboardingState store + ghi 1 lần
  signals.svelte.ts                    # nguồn đã có → tín hiệu (ipc-onboarding.md §3)
  samples.ts                           # openSample(): samples_open → lib_open_path
  wizard/{SetupWizard,LanguageStep,GenreStep,GpuStep,LevelStep,DoneStep,QuickSetupBanner}.svelte
  gpu/classify.ts                      # ClassifyGpu thuần
  genre/mapping.ts                     # hợp nhất luân phiên genre-mapping.json
  tour/{GuidedTour.svelte,Spotlight.svelte,tourEngine.ts,tour.json}
  coach/{CoachMark.svelte,scheduler.ts,coachmarks.ts}
  Launcher.svelte                      # "Xem lại hướng dẫn nhanh"
crates/literaw-app/src/commands/onboarding.rs   # onboarding_get/set_state, samples_*, app_gpu_selftest
crates/literaw-gpu/src/selftest.rs              # shader + đo
resources/samples/{manifest.json,LICENSE,<ảnh RAW>}
```
Command mới đăng ký ở `ipc/mod.rs`, `build.rs`, `capabilities/main.json`, và tăng minor `API_VERSION` cùng `UI_API_VERSION`.
### 2.2 Khởi động
`AppShell` gọi `bootOnboarding()` sau khi mount: đọc `onboarding_get_state`, chỉ `import()` wizard khi `setupVersion == null`; coach scheduler là chunk nhỏ riêng, nạp sau idle khi `coachMarksEnabled`. `app://open-paths` chỉ được host phát sau khi UI báo sẵn sàng, nên có thể tới sau khi wizard hiện: khi đó wizard thu về thanh mời (REQ-U07-02). Lỗi đọc state → vào app bình thường.
### 2.3 Wizard
Bốn bước cố định, dùng chung `OnboardingDraft`; "Tiếp" là nút mặc định (Enter). Self-test chạy **ngay khi wizard mở** (song song bước 1–2) để tới bước 3 thường đã có kết quả; safe mode → không chạy. Hộp thoại modal tự có bẫy focus (`DialogHost` chỉ là hộp xác nhận, dùng cho bước xác nhận bỏ qua). Kết thúc: `setLocale` (đã áp ở bước 1) → `settings_set` một patch `{ui:{level}, context:{suggested_profiles}}` → `onboarding_set_state` → phát `onboarding_finished`. State ghi sau cùng nên sập giữa chừng chỉ làm wizard hiện lại.
### 2.4 Tour
`tourEngine` (thuần, test được): với mỗi bước, chuyển module, chờ phần tử đầu tiên trong `helpKeys` xuất hiện (MutationObserver, 3 s; không có → bỏ bước và ghi chú), nghe tín hiệu `completeOn`, chuyển bước khi đủ `count` và con trỏ đã nhả. `requires.face` so với `hasFace` của ảnh mẫu. "Bỏ qua bước" luôn có, nên tín hiệu không tới cũng không kẹt tour (vd ảnh mẫu đã Tự động từ lần trước nên không có thay đổi). `Spotlight` vẽ bằng 4 hình chữ nhật phủ quanh mục tiêu (không dùng `clip-path` để mục tiêu vẫn nhận chuột), vị trí lời nhắc bằng `@floating-ui/dom` (đã có) với ràng buộc không giao mục tiêu.
### 2.5 Coach mark
`scheduler.ts` thuần với đồng hồ tiêm; nghe `signals.svelte.ts`. `dragging` = giữa `pointerdown` và `pointerup`/`pointercancel` (listener capture trên `window`); `dialogOpen` = có `[aria-modal="true"]`; `tourActive` từ `tourEngine`.
### 2.6 GPU self-test
Compute shader 1 MP × 3 pass (blur + LUT + tone) trên thiết bị tạm tạo từ adapter theo `settings.gpu` (`auto` → HighPerformance); đo từ submit tới khi poll xong. Kiểm hạn 5 s giữa các pass. Tier lấy từ hàm phân cấp NFR-025 của `literaw-gpu::adapters` (T-U09-05), không suy từ ms. Không tạo cửa sổ, không present.

## 3. Contracts
- `contracts/onboarding_types.ts`, `onboarding-state.schema.json`, `genre-mapping.json`, `tour.json`, `ipc-onboarding.md`.
- IPC mới: `onboarding_get_state`, `onboarding_set_state`, `app_gpu_selftest`, `samples_list`, `samples_open` (DEC-104). 05_API_CONTRACTS §11 cập nhật ở đợt đồng bộ tài liệu.
- Tín hiệu tour/coach đọc từ nguồn đã có (`ipc-onboarding.md` §3); không yêu cầu spec khác thêm sự kiện.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest) | boot quyết định, bỏ qua, ngôn ngữ, mapping thể loại, phân loại GPU, timeout, level, tour engine (lọc requires, chuyển bước), scheduler coach, i18n/lint, ảnh mẫu manifest | TC-UNIT-ONB-001…011 |
| Integration (Rust) | `app_gpu_selftest` trên GPU thật/WARP; state ghi nguyên tử; `samples_open` idempotent | TC-INT-ONB-001 |
| E2E (Playwright + tauri-driver, Windows) | lần đầu, mở kèm tệp, đổi ngôn ngữ, launcher, tour đầy đủ, bố cục 1366×768/200 %, NVDA, offline/proxy | TC-E2E-020, TC-E2E-ONB-001…008, TC-E2E-012, TC-E2E-014, TC-E2E-016, TC-E2E-021 |
| Perf | thời gian hệ thống wizard, ảnh hưởng khởi động | TC-PERF-ONB-001, TC-PERF-ONB-002 |
| Usability | n ≥ 5 người mới: wizard ≤ 60 s, tour ≤ 3 phút | TC-E2E-ONB-002, TC-E2E-ONB-005 |

## 5. Rollout
- Đợt 1 (T-U07-01…05): wizard, state, GPU self-test, trình khởi chạy. Không phụ thuộc module tính năng.
- Đợt 2 (T-U07-06…08): tour và coach mark. Bước thiếu module tự bỏ qua; tour ẩn khi chưa có ảnh mẫu.
- Người dùng bản beta cũ (không có `onboarding.json`) thấy wizard một lần. Nâng cấp sau đó không hỏi lại (Q-U07-08).

## 6. Rủi ro
- Self-test treo driver cũ → timeout, UI bỏ kết quả muộn; chạy sau khi UI đã hiển thị bước 1. Driver làm sập tiến trình → safe mode F06 chặn self-test ở lần mở sau. F06 (T-F06-08) chưa xong thì `safeMode` luôn `false`.
- Tour giòn khi UI đổi `data-help-key` → tour.json chỉ tham chiếu tool-leaf; test T-U07-06 kiểm mọi `helpKeys` tồn tại trong locales.
- Coach mark gây phiền → giới hạn tần suất, tắt một chạm, không hiện khi bận.
- Ảnh mẫu làm bộ cài vượt cổng 80 MB (DEC-125) → đo ở T-U07-12 trước khi gộp; không vừa thì giảm ảnh hoặc mở CHG, không nới cổng.
