---
id: VER-U07
spec: SPEC-U07
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U07

> Skeleton — điền khi các task Done.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-U07-01 | REQ-U07-01, -03, -13 | TC-E2E-020, TC-UNIT-ONB-001 | Đạt (unit) | TC-UNIT-ONB-001 (`boot.test.ts`, `wizard.test.ts`): nạp lười khi `setupVersion==null`, 4 lần Enter hoàn tất, ghi `settings_set` trước `onboarding_set_state`, phát `onboarding_finished`. |
| AC-U07-02 | REQ-U07-02 | TC-E2E-ONB-001 | Một phần (unit) | `boot.test.ts` (TC-UNIT-ONB-001): `app://open-paths` thu wizard về `QuickSetupBanner`, giữ `setupVersion=null`, bấm thanh mời mở lại wizard. |
| AC-U07-03 | REQ-U07-04 | TC-PERF-ONB-001, TC-E2E-ONB-002 | Chưa chạy | |
| AC-U07-04 | REQ-U07-05 | TC-UNIT-ONB-002, TC-E2E-020 | Đạt (unit) | TC-UNIT-ONB-002 (`wizard.test.ts`): nút Bỏ qua / `Esc` mở `DialogHost` xác nhận, ≤ 2 lần bấm, giữ bước đã xác nhận và áp mặc định cho bước còn lại (`skipped=true`). |
| AC-U07-05 | REQ-U07-06, -07 | TC-UNIT-ONB-003, TC-E2E-ONB-003 | Đạt (unit) | TC-UNIT-ONB-003 (`wizard.test.ts`): mặc định vi trên OS en kèm nhãn gợi ý English, đổi ngôn ngữ tại chỗ không reload. |
| AC-U07-06 | REQ-U07-08 | TC-UNIT-ONB-004 | Đạt | TC-UNIT-ONB-004: chọn tối đa 3 thể loại, hợp nhất luân phiên tối đa 6 hồ sơ và đối chiếu hợp đồng. |
| AC-U07-07 | REQ-U07-09, -11 | TC-UNIT-ONB-005, TC-INT-ONB-001 | Một phần (chờ máy thật Tier B Windows) | TC-UNIT-ONB-005: phân loại GPU và runtime AI bằng dữ liệu mô phỏng. TC-INT-ONB-001: `cargo test -p literaw-gpu --test selftest` (5/5 pass; `llvmpipe` Vulkan Tier C 73–112 ms) và `cargo test -p literaw-app --lib selftest_tests` (4/4 pass, gồm vòng IPC `app_gpu_selftest`). |
| AC-U07-08 | REQ-U07-10 | TC-UNIT-ONB-006, TC-E2E-012 | Đạt (unit) | TC-UNIT-ONB-006 (`wizard.test.ts`): quá hạn 5 s bỏ kết quả muộn + log `warn`, `E_GPU_DEVICE_LOST` không crash, safe mode không gọi `app_gpu_selftest`, nút Tiếp không bị chặn. |
| AC-U07-09 | REQ-U07-12 | TC-UNIT-ONB-007 | Đạt (unit) | TC-UNIT-ONB-007: gợi ý chế độ, lưu và khôi phục trình độ, thử lại khi lưu lỗi. |
| AC-U07-10 | REQ-U07-14 | TC-E2E-ONB-004 | Một phần (component) | `launcher.test.ts`: trình khởi chạy, "Bật lại gợi ý" ở trình khởi chạy và Cài đặt, wizard mở lại bằng trạng thái trên đĩa, mục menu Trợ giúp. T-U07-06 nối `onstarttour` từ trình khởi chạy và wizard; E2E trên Windows chưa chạy. |
| AC-U07-11 | REQ-U07-15, -16, -24 | TC-E2E-020, TC-E2E-ONB-005, TC-UNIT-ONB-008 | Một phần (unit và component) | TC-UNIT-ONB-008: 7/7 test trong `tourEngine.test.ts` và `signals.test.ts`; đối chiếu 6 bước với hợp đồng, kiểm chuỗi vi/en, mở bản sao qua IPC mô phỏng, chuyển bước theo nguồn và số lần của tín hiệu sau khi nhả con trỏ, bỏ qua, điều hướng bằng Tab trong lời nhắc và thoát bằng Esc. |
| AC-U07-12 | REQ-U07-17 | TC-UNIT-ONB-008, TC-E2E-016 | Một phần (unit và component) | TC-UNIT-ONB-008: kiểm mục tiêu thay thế của bước hướng dẫn, tự bỏ qua sau 3 giây, bỏ bước Retouch nếu ảnh không có khuôn mặt, hiện danh sách bước đã bỏ qua và đóng tour nếu danh mục ảnh rỗng. Kiểm proxy chờ E2E. |
| AC-U07-13 | REQ-U07-18 | TC-E2E-ONB-006, TC-E2E-014 | Chưa chạy | |
| AC-U07-14 | REQ-U07-19, -20 | TC-UNIT-ONB-009 | Đạt (unit và component) | `coach.test.ts`: giãn cách 120 s, hàng chờ 1, chặn khi kéo/tour/dialog, lưu đã thấy/tắt gợi ý, Esc và axe-core. `coachTriggers.test.ts`: 4/4 test cho CM-01…07, tín hiệu một lần mỗi help key, Mask xuất hiện, bỏ mục tiêu thiếu/ẩn hoặc biến mất khi chờ, và bộ đếm 5 phút khi cửa sổ hiển thị. |
| AC-U07-15 | REQ-U07-21, -22 | TC-E2E-ONB-007, TC-E2E-021, TC-UNIT-ONB-010 | Đạt (unit) | TC-UNIT-ONB-010 (`wizard.test.ts`): axe-core 0 lỗi serious/critical, bẫy focus modal, ẩn nút tour khi `samples_list` rỗng; `i18n-check` 0 lỗi, `eslint` sạch. Anchor khởi chạy `01-bat-dau-nhanh#xem-lai-huong-dan-nhanh` (T-U07-09): `i18n-check` không cảnh báo ANCHOR. |
| AC-U07-16 | REQ-U07-23 | TC-E2E-016, TC-E2E-ONB-008 | Chưa chạy | |
| AC-U07-17 | REQ-U07-24, -25 | TC-UNIT-ONB-011, TC-PERF-ONB-002 | Một phần (PERF chưa chạy) | `cargo test -p literaw-app --test onboarding`: TC-UNIT-ONB-011 pass; `vite build` tách riêng chunk `SetupWizard` (16.10 kB / 5.74 kB gzip) và `QuickSetupBanner` (0.77 kB / 0.42 kB gzip), bundle chính không chứa mã wizard. |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-ONB-001…011, TC-INT-ONB-001, TC-E2E-ONB-001…008, TC-PERF-ONB-001…002; cập nhật mô tả TC-E2E-020 ("tour 6 bước", DEC-103).

T-U07-01 (2026-12-25): 7/7 test trong `crates/literaw-app/tests/onboarding.rs` pass, gồm TC-INT-ONB-001 (chỉ phần state + samples; phần GPU self-test thuộc T-U07-02) và TC-UNIT-ONB-011.
T-U07-02 (2026-12-26): 5/5 test trong `crates/literaw-gpu/tests/selftest.rs` và 4/4 test trong `literaw-app` (`selftest_tests`) pass cho TC-INT-ONB-001 (`app_gpu_selftest`: 1 MP × 3 pass blur/LUT/tone, dùng lại `adapters::classify_tier`, phát hiện WARP, hạn 5 s giữa các pass, `E_GPU_UNAVAILABLE`/`E_GPU_DEVICE_LOST`/`E_TIMEOUT`). Chạy thực tế trên WSL Vulkan `llvmpipe (LLVM 22.1.2, 256 bits)` (Tier C): 73–112 ms; số đo trên máy Windows Tier B thật còn chờ runner Windows.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Wizard hiện sau shell | ≤ 1 s | | Tier B | |
| Thời gian hệ thống wizard | ≤ 6 s (B) / ≤ 10 s (C) | | | |
| GPU self-test | ≤ 2 s | 73–112 ms (llvmpipe, WSL; chờ máy thật Tier B) | Tier C (WSL) / chờ Tier B | Một phần |
| Ảnh hưởng khởi động | ≤ 5 ms | | Tier B | |

## 3. Usability (n ≥ 5 người mới)
| Chỉ số | Mục tiêu | Trung vị | p90 | Ghi chú |
|---|---|---|---|---|
| Hoàn tất wizard | ≤ 60 s | | | |
| Hoàn tất tour | ≤ 3 phút | | | |
| Bỏ qua thiết lập | (theo dõi) | | | |

## 4. i18n / A11y / Riêng tư
- [ ] vi/en đủ  - [ ] NVDA wizard + tour  - [ ] 1366×768, 200 %  - [ ] 0 kết nối mạng  - [ ] license ảnh mẫu

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 5, 6, 9, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U07-01…08 đã chốt ở CHG-0067 (spec §9).
- [ ] Ảnh mẫu: nguồn, CC0, model release đã ký (T-U07-12, cần người).
- [ ] Kích thước bộ cài khi có ảnh mẫu, so với cổng DEC-125 (T-U07-12).
- [ ] Self-test không chạy ở safe mode, kiểm trên bản có T-F06-08.

## 7. Ký duyệt
QA: ___  UX Lead: ___  Tech Lead: ___  PM: ___  Legal (ảnh mẫu): ___
