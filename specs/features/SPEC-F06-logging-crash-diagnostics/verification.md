---
id: VER-F06
spec: SPEC-F06
status: Draft
date: 2026-12-26
---
# Báo cáo kiểm chứng — SPEC-F06

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F06-01 | REQ-F06-01, -17 | TC-UNIT-LOG-003, TC-UNIT-LOG-007 | Pass (local) | T-F06-02: `cargo test -p literaw-telemetry --test writer` (xoay vòng ≤ 7 tệp, JSON hợp lệ); T-F06-12: `cargo test -p literaw-telemetry --test retention` (dọn log ≤ 7 tệp/7 ngày, crash ≤ 10 báo cáo/30 ngày, giữ `ledger.json`); T-F06-08: `cargo test -p literaw-telemetry --lib crash::ledger_tests` (dọn crash khi khởi động qua `CrashLedger::record_start`) |
| AC-F06-02 | REQ-F06-02 | TC-UNIT-LOG-008 | Pass (local) | T-F06-03: `cargo test -p literaw-telemetry --test init` (directive `literaw_core=trace`; verbose 24 h với clock giả) |
| AC-F06-03 | REQ-F06-03, -04 | TC-UNIT-LOG-001, TC-UNIT-LOG-002 | Pass (local), có ngoại lệ §6 (đường dẫn có khoảng trắng) | PR T-F06-01: `cargo test -p literaw-telemetry` (6 test, proptest 10 000 ca) |
| AC-F06-04 | REQ-F06-05, -06 | TC-UNIT-LOG-004 | Pass (local) | T-F06-02: `cargo test -p literaw-telemetry --test writer` (p99 ≤ 5 µs với đĩa treo 2 s; tạo lại thư mục ≤ 30 s) |
| AC-F06-05 | REQ-F06-07 | TC-UNIT-LOG-005 | Pass (local) | T-F06-05: `cargo test -p literaw-telemetry --test panic` (panic luồng phụ → tệp hợp lệ schema, ≤ 64 KB, PII scan = 0); T-F06-07: `cargo test -p literaw-app --features debug-commands --lib commands::debug` (`dev_debug_crash{kind:"panic"}` → `*-panic.json` + `E_UNKNOWN`) |
| AC-F06-06 | REQ-F06-08, -09 | TC-INT-LOG-001, TC-INT-LOG-002 | Pass (WSL + Windows MSVC) | T-F06-06: `cargo test -p literaw-telemetry --test crash` (6 test server); T-F06-07 (PR #467): `cargo test -p literaw-telemetry --test crash_client` xanh trên cả WSL Linux và Windows MSVC (`win-run`: TC-INT-LOG-001 4 loại crash thật `access_violation`, `stack_overflow`, `abort`, `cpp_throw` qua `literaw-testffi` → MDMP ≤ 5 MB + `.dmp.json` hợp lệ schema, PII = 0; TC-INT-LOG-002 monitor vắng/thoát sớm → `InProcessFallback` + `warn`); `cargo test -p literaw-app --features debug-commands --lib commands::debug` (`dev_debug_crash` chỉ bật theo feature `debug-commands`) |
| AC-F06-07 | REQ-F06-10, -12 | TC-INT-LOG-003, TC-INT-LOG-006 | Pass (local) | T-F06-08: `cargo test -p literaw-telemetry --lib crash::ledger_tests` + `cargo test -p literaw-app --lib commands::diagnostics` (`app_crash_list`, `app_crash_dismiss`, event `app://crash-pending`). T-F06-11: `vitest run src/lib/diagnostics/diagnostics.test.ts` (`CrashNotice.svelte`: ẩn nút "Gửi báo cáo" khi `crashReportsConsent=false`, chỉ hiện khi `true`; hỗ trợ vi/en, Esc đóng, focus trap). T-F06-13: `cargo test -p literaw-app --test no_network` (`TC-INT-LOG-006`: 0 kết nối tới proxy bẫy khi consent tắt; `literaw-telemetry` không có crate mạng; CSP `connect-src` chỉ nội bộ; `tools/ci/pii-scan.ps1` trên log, panic report, ledger, gói zip = 0), chạy trên WSL + Windows PowerShell. Proxy bẫy không thấy socket thô. Đường dẫn có khoảng trắng trong chuỗi tự do chưa được che trọn (xem §6). |
| AC-F06-08 | REQ-F06-11 | TC-INT-LOG-003 | Pass (local) | T-F06-08: `cargo test -p literaw-telemetry --lib crash::ledger_tests` (3 lần khởi động không sạch trong 10 phút → `safe_mode=true`; thoát sạch → tắt `safe_mode`) + `cargo test -p literaw-app --lib ipc::version` (`app_get_state().safeMode=true`). T-F06-11: `CrashNotice.svelte` hiển thị banner `common.safe_mode.{banner,exit}` khi `safeMode=true` (vi/en). |
| AC-F06-09 | REQ-F06-13, -14 | TC-INT-LOG-004, TC-INT-LOG-005 | Pass (local) | T-F06-10: `cargo test -p literaw-telemetry --test bundle` (release: ~21 MB (≤ 20 MiB) trong 274 ms; PII = 0); `cargo test -p literaw-app --test diagnostics`. T-F06-11: `vitest run src/lib/diagnostics/diagnostics.test.ts` (`DiagnosticsDialog.svelte`: gọi `app_diagnostics_preview`, hiển thị danh sách tệp + text preview, cảnh báo khi tick minidump, gọi `app_diagnostics_create`). Chưa kiểm trên Windows; chưa chạy qua job (REQ-F04-21 chưa có `JobKind` chẩn đoán). |
| AC-F06-10 | REQ-F06-15 | TC-UNIT-LOG-006 | Pass (local) | T-F06-09: `cargo test -p literaw-app --test frontend_log` (100 lỗi → 20 bản ghi `ui` + 1 "đã bỏ 80", ≤ 4 KB); `vitest run diagnostics` (4 test) |
| AC-F06-11 | REQ-F06-16 | TC-UNIT-LOG-009 | Pass (local) | T-F06-04: `cargo test -p literaw-telemetry --test spans` (5 span `node` với trường `cache`) |
| AC-F06-12 | REQ-F06-18 | TC-UNIT-LOG-010 | Pass (local) | T-F06-04: `cargo tree -p literaw-telemetry -e normal` không có `tracing-tracy` (0 dòng); `--features tracy` có `tracing-tracy v0.11.4` |
| AC-F06-13 | REQ-F06-19 | TC-UNIT-LOG-011 | Pass (local) | T-F06-03: `cargo test -p literaw-telemetry --test init` (logs_dir tùy chọn; vắng → mặc định). Gói chẩn đoán chưa có. |

**Tổng hợp AC (2026-12-26, T-F06-15):** 13/13 AC có bằng chứng test trong bảng trên. Chạy lại cục bộ trên WSL trong task này: `cargo test -p literaw-telemetry` (mọi suite xanh); `cargo test -p literaw-app --test frontend_log --test diagnostics --test no_network` (xanh). Chưa chạy lại: `win-run`, `vitest`, `pnpm e2e`. Còn mở: AC-F06-03 và -07 có ngoại lệ đường dẫn có khoảng trắng (§6); AC-F06-09 chưa kiểm trên Windows; TC-PERF-LOG-002 (RSS monitor) chưa làm và TC-PERF-LOG-001 vượt ngân sách (xem §2, T-F06-14 Partial).

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-LOG-001…010, TC-INT-LOG-001…006, TC-PERF-LOG-001…002.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Ghi log info p50 / p99 | ≤ 2 µs / ≤ 5 µs | 2.59 µs (criterion mean, p50/p99 chưa tách) | WSL2 dev | Không |
| Bản ghi bị lọc | ≤ 20 ns | 0.19 ns (criterion) | WSL2 dev | Có |
| RSS monitor | ≤ 15 MB | | Tier B | |
| Đóng góp RAM idle | ≤ 25 MB | | Tier B | |
| Minidump | ≤ 5 MB | | Win CI | |
| Gói chẩn đoán | ≤ 20 MB, ≤ 5 s | | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng. Thủ công: mở 1 minidump mỗi loại bằng WinDbg với PDB từ CI — người kiểm: QA.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en `common.crash.*`, `common.safe_mode.*`, `common.diagnostics.*`  - [x] tooltip 3 tool-leaf  - [ ] guide `12-cau-hoi-thuong-gap#gui-goi-chan-doan`, `#che-do-an-toan`  - [x] dialog bàn phím/focus trap

## 5. Hiến chương
- [ ] Điều 1.2–1.4, 3.4, 8, 10, 12.1 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-F06-01…07 (trạng thái); xác nhận Legal về minidump (Q-F06-03).
- `Redactor::redact_text` (lớp 2) dừng đường dẫn trong chuỗi tự do tại khoảng trắng: `...\Chị Lan.ARW` trong thông điệp panic/JS còn lại `Lan.ARW` (REQ-F06-03). `PathField` (lớp 1) không bị. Cần task sửa `redact.rs`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q-F06-03: Legal xác nhận phân loại minidump theo Luật 91/2025/QH15 + NĐ 356/2025 và cập nhật NFR-050/07_SECURITY §6 trước Beta.
- [ ] V-Q-F06-05: Hiệu chỉnh ngưỡng safe mode (3 crash/10 phút) bằng dữ liệu beta; UX duyệt banner (S2).
- [ ] V-Q-F06-06: Beta: đối chiếu crash-free sessions nội bộ (phiên sạch cục bộ) với Sentry opt-in cho NFR-031.
- [ ] V-Q-F06-07: Legal rà rủi ro từ điển tên tệp với salt theo cài đặt trước S2 kết thúc.
