---
id: VER-U09
spec: SPEC-U09
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U09

> Bằng chứng T-U09-13 từ `pnpm exec playwright test -c e2e/settings` dùng Chromium và IPC giả lập (9/9). Quy trình Windows ở [tools/bench/settings](../../../tools/bench/settings/README.md).

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-U09-01 | REQ-U09-01, -02 | TC-UNIT-SET-001, TC-INT-SET-001 | Đạt | TC-UNIT-SET-001 đạt (`cargo test -p literaw-core --test settings_migrate`, 5/5, T-U09-01); TC-INT-SET-001 đạt (`cargo test -p literaw-core --test settings_store`, kill 200 lần, T-U09-02) |
| AC-U09-02 | REQ-U09-03 | TC-UNIT-SET-002 | Đạt | TC-UNIT-SET-002 đạt (`cargo test -p literaw-core --test settings_store`: load lenient từng trường + log path không lộ giá trị, backup `.corrupt-<ts>`, `schema_version` mới hơn giữ nguyên tệp, T-U09-02) |
| AC-U09-03 | REQ-U09-04, -05 | TC-UNIT-SET-009, TC-E2E-SET-001, TC-E2E-019 | Một phần | TC-UNIT-SET-009 đạt (Vitest `tests/settings/general.test.ts`): đổi giao diện và cài đặt gợi ý qua `settings_set`, áp dụng ngay, xác nhận trước khi đặt lại bằng hộp thoại U01 (T-U09-04). T-U09-13: Chromium + IPC giả lập mở bằng `Ctrl+,`, áp giao diện và giữ mục gần nhất, Esc từ ô tìm kiếm trả focus. Còn đo 300/200 ms và kiểm tra lưu tệp ở desktop. |
| AC-U09-04 | REQ-U09-06 | TC-UNIT-SET-003 | Đạt | TC-UNIT-SET-003 (vitest `tests/settings/search.test.ts`: "bo nho dem", "shortcut", ≤ 100 ms; T-U09-03) |
| AC-U09-05 | REQ-U09-07 | TC-UNIT-SET-004 | Đạt | TC-UNIT-SET-004 (vitest `tests/settings/{registry,page}.test.ts`; T-U09-03) |
| AC-U09-06 | REQ-U09-08 | TC-UNIT-SET-009, TC-E2E-SET-002, TC-E2E-014 | Một phần | TC-UNIT-SET-009 đạt (Vitest `tests/settings/general.test.ts`): đổi ngôn ngữ, nền vùng ảnh và cỡ chữ ngay trên giao diện hiện tại, áp cỡ chữ đã lưu khi khởi động (T-U09-04). T-U09-13: Chromium 1366×768, font và DPI 150%, duyệt mọi mục bằng en và văn bản vi kéo dài, không tràn ngang vùng nội dung. Có ảnh chụp. Còn đo thời gian đổi ngôn ngữ và DPI đa màn hình Windows. |
| AC-U09-07 | REQ-U09-09 | TC-INT-SET-002, TC-E2E-SET-003 | Một phần | TC-INT-SET-002 đạt (`cargo test -p literaw-gpu --test adapters`, 6/6, máy mock, T-U09-05); Vitest `tests/settings/gpuPicker.test.ts` kiểm tra UI với IPC giả lập: đủ Intel/NVIDIA/WARP, thông tin adapter, dấu đang dùng, lý do bị chặn và nút kiểm tra lại GPU. Vulkan chỉ chọn được ở chế độ Nâng cao và có nhãn thử nghiệm (T-U09-14). T-U09-13: Chromium thấy thông tin driver, WARP, adapter bị khóa và cổng chế độ Vulkan qua danh sách giả lập. Còn GPU và self-test thật. |
| AC-U09-08 | REQ-U09-10, -13 | TC-PERF-SET-001, TC-INT-SET-003 | Một phần | TC-INT-SET-003 đạt với driver giả lập (`cargo test -p literaw-app --test gpu_switch`): 30 thao tác còn nguyên trong phiên và sidecar, `app_get_info.gpu` đổi, từ chối id lạ, adapter bị chặn, backend không hỗ trợ và lần đổi thứ hai. Driver thật mới chạy qua llvmpipe trên Linux. Còn thiếu: app chưa có thiết bị GPU dùng chung, nên driver thật chỉ chạy bài tự kiểm tra trên adapter đích rồi bỏ thiết bị; ảnh chưa được render trên GPU đó (T-P11-21). AI chỉ ghi nhận adapter vì chưa có `InferenceService`, nên chưa phát `ai://runtime-changed`. `AtomicLedger` chưa nhận ngân sách mới. TC-PERF-SET-001 (≤ 5 s) chưa đo trên Windows hai GPU. |
| AC-U09-09 | REQ-U09-11 | TC-INT-SET-004 | Một phần | TC-INT-SET-004 đạt với driver giả lập (cùng lệnh trên): `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` và lỗi khi render lại đều quay về adapter cũ trước khi phát `job://failed`; `gpu.adapter` không đổi, `pending_switch` bị xóa. Vitest `tests/settings/gpuPicker.test.ts` kiểm tra xác nhận, nhận lỗi hoàn nguyên theo đúng job ID kể cả khi sự kiện đến trước phản hồi IPC, khôi phục lựa chọn và hiện toast có gợi ý trình điều khiển cùng liên kết đến FAQ (T-U09-14). Chưa đo thời gian hoàn nguyên trên GPU thật. T-U09-13: Chromium kiểm tra lựa chọn trở lại Auto và liên kết FAQ khi nhận job lỗi giả lập. |
| AC-U09-10 | REQ-U09-12 | TC-INT-SET-005 | Một phần | `cargo test -p literaw-app --test gpu_switch` (3 ca TC-INT-SET-005) kiểm tra tệp cài đặt qua các lần nạp: giữ cấu hình cũ nếu đổi dở, lần khởi động thứ ba về `auto`/DX12, xóa đúng cờ khi hoàn tất khởi động. Plugin gọi dọn cờ sau 60 s tính từ `Ready` hoặc khi thoát sạch. Chưa kiểm tra vòng đời trên Windows. `StartupRecovery::Reverted` chỉ có trong trạng thái Rust, chưa có tín hiệu IPC cho banner `common.safe_mode.gpu_reverted`. |
| AC-U09-11 | REQ-U09-14 | TC-INT-SET-006, TC-UNIT-SET-010, TC-PERF-SET-002 | Một phần | TC-INT-SET-006 đạt (`cargo test -p literaw-app`: `settings_wiring` 2/2 + `threads_setting_resizes_pool`, T-U09-16); TC-UNIT-SET-010 đạt (Vitest `tests/settings/performance.test.ts`, 4/4: chất lượng preview, kẹp khoảng luồng 0–64 & số ảnh mở 1–3, gợi ý RAM/VRAM và cảnh báo < 12 GB, xác nhận đặt lại, T-U09-06); TC-PERF-SET-002 chưa chạy |
| AC-U09-12 | REQ-U09-15, -16 | TC-INT-SET-007, TC-E2E-SET-004 | Một phần | TC-INT-SET-007 đạt (`cargo test -p literaw-app --test cache_stats`, T-U09-08): ước tính từ bộ đếm DB trước, quét nền `cache.scan` sau, model không tính là cache, giới hạn lấy từ cài đặt. TC-UNIT-SET-005 đạt (T-U09-15): UI gọi lại khi quét xong, chặn giới hạn thumbnail ngoài khoảng. T-U09-13: Chromium hiển thị ước tính giả lập và chặn cả 0,5/60 GB. Còn đo ngưỡng 500 ms và xác minh LRU theo giới hạn thumbnail (T-U02-CHG8-01). |
| AC-U09-13 | REQ-U09-17 | TC-INT-SET-008, TC-E2E-019 | Một phần | TC-INT-SET-008 đạt (`cargo test -p literaw-app --test cache_stats`, T-U09-08): xóa 3.000 thumbnail + 50 kết quả AI + tệp tạm, `freedBytes` > 0, hash sidecar/preset/model/settings/ảnh gốc không đổi, liên kết trong `temp` không bị đi theo. T-U09-13: Chromium xác nhận xóa và nhận số byte giải phóng giả lập. Còn đo tốc độ cuộn khi xóa thật. |
| AC-U09-14 | REQ-U09-18 | TC-INT-SET-009, TC-E2E-018 | Một phần | TC-INT-SET-009 đạt (`cargo test -p literaw-app --test move_dir`, 9/9, và `cargo test -p literaw-io --lib library::index`, T-U09-09): sao chép (tmp+rename) → xác minh (100 % kích thước, blake3 toàn tệp `index.db` + 10 % mẫu) → chuyển cài đặt/`LibraryIndex` → chỉ xóa đúng tệp đã chép; đích Unicode, checkpoint WAL + đóng `index.db`, khóa ghi cache (đọc-only vẫn chạy), kiểm dung lượng × 1,1 (`E_EXPORT_DISK`), hủy ≤ 2 s dọn sạch đích, hoàn nguyên khi lỗi xác minh/I/O, chế độ `start_fresh`. TC-UNIT-SET-005 đạt (T-U09-15): UI xác nhận đường dẫn Unicode, hiển thị tiến độ và gửi lệnh hủy. T-U09-13: Chromium chuyển nguyên đường dẫn Unicode vào IPC giả lập, gửi đúng job ID khi hủy và giữ vị trí cũ. Còn đo thông lượng ≥ 80 % Explorer trên Windows/ổ mạng thật. |
| AC-U09-15 | REQ-U09-19, -25 | TC-UNIT-SET-005, TC-E2E-016 | Một phần | TC-UNIT-SET-005 đạt (Vitest, 3/3, T-U09-15): hiển thị kiểu sidecar và thư mục log ở chế độ chỉ đọc, ẩn cấu hình dự phòng, lưu số bước History và xác nhận trước khi xóa cache. T-U09-13: Chromium chặn HTTP/WebSocket ngoài máy và ghi nhận 0 yêu cầu trong bộ test Settings. Còn proxy toàn tiến trình và kiểm tra tệp trên desktop. |
| AC-U09-16 | REQ-U09-20 | TC-UNIT-SET-006, TC-E2E-SET-005 | Một phần | TC-UNIT-SET-006 đạt (vitest `tests/settings/shortcuts.test.ts` + `tests/settings/keycapture.test.ts`: bộ `lightroom` nhãn trung tính, tìm không dấu, thêm/xóa/đặt lại phím, cập nhật trực tiếp menu/tab/tooltip qua bảng hiệu lực, ghi chú hành động mất phím mặc định, T-U09-10/T-U09-11). T-U09-13: Chromium đổi bộ phím, kiểm tra Thư viện trong bảng tra, thêm Undo và đặt lại override qua IPC giả lập. Còn kiểm tra trên desktop. |
| AC-U09-17 | REQ-U09-21, -22 | TC-UNIT-SET-007, TC-E2E-SET-006 | Một phần | TC-UNIT-SET-007 đạt (vitest `tests/settings/shortcuts.test.ts` + `tests/settings/keycapture.test.ts`: `KeyCapture` bỏ qua IME, từ chối phím dành riêng/chỉ bổ trợ, `Esc` hủy không đóng SettingsPage, hộp xung đột `Ctrl+Shift+KeyS` Hủy/Thay thế 0 xung đột, T-U09-10/T-U09-11). T-U09-13: Chromium bỏ qua composition giả lập, từ chối Alt+F4, hủy và thay thế xung đột Đồng bộ. Còn Telex/VNI thật. |
| AC-U09-18 | REQ-U09-23 | TC-UNIT-SET-008 | Đạt | TC-UNIT-SET-008 đạt (vitest `tests/settings/shortcuts.test.ts` + `tests/settings/keycapture.test.ts`: bỏ hành động lạ kèm báo cáo trên UI, từ chối tệp xung đột/dành riêng/schema lỗi, xuất rồi nhập lại khớp `overrides`, T-U09-10/T-U09-11) |
| AC-U09-19 | REQ-U09-24 | TC-E2E-SET-007, TC-E2E-021, TC-E2E-013 | Một phần | Mục Phím tắt đạt kiểm tra unit a11y + 4 trường tool-leaf (`tests/settings/keycapture.test.ts`, axe 0 vi phạm nghiêm trọng, ESLint + i18n-check 0 lỗi, T-U09-11); T-U09-12 bổ sung anchor hướng dẫn tùy chỉnh phím tắt/bộ nhớ đệm và liên kết locale, `pnpm i18n:check` 0 lỗi. T-U09-13: duyệt mục bằng bàn phím và axe 0 serious/critical trong Chromium vi/en sáng/tối. Sau khi ghi phím, focus có thể về body, khiến Esc không đóng Cài đặt. Còn NVDA và kiểm tra sửa phím chỉ bằng bàn phím trên Windows. |
| AC-U09-20 | REQ-U09-26 | TC-PERF-SET-003 | Một phần | T-U09-13: Chromium chỉ tải SettingsPage sau khi mở. Còn đo working set cây tiến trình sau 10 vòng trên Windows Tier B. |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SET-001…008, TC-INT-SET-001…009, TC-PERF-SET-001…003, TC-E2E-SET-001…007; cập nhật TC-E2E-019 (bỏ "đổi đơn vị" — không có cài đặt đơn vị ở 1.0; thêm đổi GPU, phím tắt).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Mở Cài đặt | ≤ 300 ms | 47,2 ms (từ phím đến DOM) | WSL, Chromium, IPC giả lập | Chưa đo Tier B |
| Áp thay đổi UI | ≤ 200 ms | 1,8 ms (từ đổi giao diện đến DOM) | WSL, Chromium, IPC giả lập | Chưa đo Tier B |
| Tìm kiếm | ≤ 100 ms | | Tier B | |
| Đổi GPU / rollback | ≤ 5 s | | máy 2 GPU | |
| `cache_stats` | ≤ 500 ms | | Tier B | |
| RAM sau mở/đóng | tăng ≤ 10 MB | | Tier B | |

## 3. Ma trận GPU
| Máy | Adapter | Backend | Đổi nóng | Rollback | Ghi chú |
|---|---|---|---|---|---|
| Chờ host Windows | NVIDIA | DX12 / Vulkan | Chưa đo | Chưa đo | Driver và model GPU cần ghi khi đo |
| Chờ host Windows | AMD | DX12 / Vulkan | Chưa đo | Chưa đo | |
| Chờ host Windows | Intel | DX12 / Vulkan | Chưa đo | Chưa đo | |
| Chờ host Windows hai GPU | Intel + GPU rời | DX12 / Vulkan | Chưa đo | Chưa đo | Kiểm tra cả hai chiều |

## 4. i18n / A11y / Riêng tư
- [ ] vi/en đủ  - [ ] 150 % + pseudo-locale  - [ ] NVDA + bàn phím  - [ ] IME Telex/VNI khi ghi phím  - [ ] 0 kết nối mạng

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 5, 6, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U09-01…08 đã đóng (CHG-009, CHG-0053).
- Còn phải đo working set (TC-PERF-SET-003) và kiểm tra NVDA, Telex/VNI thật.
- Còn phải đo: Vulkan trên Windows (chưa có số liệu nào), đổi GPU ≤ 5 s trên máy 2 GPU thật, preview Thấp ≥ 30 FPS trên Tier C.
- SPEC-U01 `verification.md` §6 (T-U01-CHG9-01, `actionId` lệch): đã xử lý ở CHG-0053; ghi chú bên U01 gỡ ở đợt sync.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  UX Lead: ___  PM: ___
