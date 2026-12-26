---
id: TASKS-F06
spec: SPEC-F06
status: Draft
---
# Tasks — SPEC-F06

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en cho chuỗi UI; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep.

Đồ thị: `01 → 02 → 03 → {04, 05, 09, 12, 14}`; `05 → 06 → 07 → 08`; `{03, 05} → 10 → 11`; `{08, 10} → 13`; tất cả → 15. IMP liên quan: IMP-FND-008.

## T-F06-01 — Redactor + PathField/Redacted + proptest
- **Refs:** REQ-F06-03, REQ-F06-04, AC-F06-03, `contracts/redaction-rules.md`
- **Depends:** SPEC-F00
- **Files:** `crates/literaw-telemetry/src/redact.rs`, `crates/literaw-telemetry/Cargo.toml`, `crates/literaw-telemetry/tests/redact.rs`, `Cargo.toml` (workspace member)
- **Mô tả:** Redactor + PathField/Redacted + proptest.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-001 (bảng §2), TC-UNIT-LOG-002 (proptest 10 000 ca)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #11)

## T-F06-02 — RotatingJsonWriter + hàng đợi không chặn
- **Refs:** REQ-F06-01, REQ-F06-05, REQ-F06-06, AC-F06-01, AC-F06-04
- **Depends:** T-F06-01
- **Files:** `crates/literaw-telemetry/src/writer.rs`, tests
- **Mô tả:** Size 10 MB × 7, tuổi 7 ngày; `crossbeam-channel` bounded 8192; chính sách drop; ring buffer RAM khi đĩa lỗi; tái tạo thư mục 30 s (clock inject).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-003, TC-UNIT-LOG-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #19)

## T-F06-03 — `init_logging`: Registry, EnvFilter (reload), JSON layer, ring buffer layer, console dev
- **Refs:** REQ-F06-01, REQ-F06-02, REQ-F06-19, AC-F06-02, AC-F06-13
- **Depends:** T-F06-02
- **Files:** `crates/literaw-telemetry/src/init.rs`, `crates/literaw-app/src/main.rs` (gọi init sớm), tests
- **Mô tả:** `init_logging`: Registry, EnvFilter (reload), JSON layer, ring buffer layer, console dev; thư mục log đọc từ `settings.paths.logs_dir` (mặc định `%LOCALAPPDATA%\LiteRAW\logs`; CHG-009).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-008 (directive, verbose 24 h với clock giả), TC-UNIT-LOG-011 (`logs_dir` tùy chọn)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #37)

## T-F06-04 — Quy ước span + helper + tài liệu
- **Refs:** REQ-F06-16, AC-F06-11, REQ-F06-18
- **Depends:** T-F06-03
- **Files:** `crates/literaw-telemetry/src/spans.rs`, `crates/literaw-telemetry/README.md`, tests
- **Mô tả:** Macro/hằng tên span; layer test đếm span `node`; feature `tracy` (dev) + test release không có.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-009, TC-UNIT-LOG-010
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #41)

## T-F06-05 — Panic hook + báo cáo JSON
- **Refs:** REQ-F06-07, AC-F06-05, `contracts/crash-report.schema.json`
- **Depends:** T-F06-03
- **Files:** `crates/literaw-telemetry/src/panic.rs`, tests
- **Mô tả:** Panic hook + báo cáo JSON.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-005 (panic trong luồng phụ → tệp hợp lệ schema, PII scan = 0)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #50)

## T-F06-06 — Crash monitor process (`--crash-monitor`, minidumper server)
- **Refs:** REQ-F06-08, REQ-F06-09
- **Depends:** T-F06-05
- **Files:** `crates/literaw-telemetry/src/crash.rs` (server), `crates/literaw-app/src/main.rs` (nhánh argv trước Tauri)
- **Mô tả:** Server minidumper ghi `.dmp` + `.dmp.json`; vòng đời theo pipe; thoát khi main thoát; timeout 10 s.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-LOG-001 (khung test chạy trên windows-latest)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #62)

## T-F06-07 — Client crash-handler + `dev_debug_crash` + fallback in-process
- **Refs:** REQ-F06-08, REQ-F06-09, AC-F06-06
- **Depends:** T-F06-06, SPEC-F04 T-F04-04 (builder đăng ký command)
- **Files:** `crates/literaw-telemetry/src/crash.rs` (client), `crates/literaw-app/src/commands/debug.rs` (cfg feature), `crates/literaw-testffi/` (thư viện C++ nhỏ ném exception — chỉ test)
- **Mô tả:** Client crash-handler + `dev_debug_crash` + fallback in-process.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-LOG-001 (4 loại crash), TC-INT-LOG-002 (monitor vắng → app chạy + warn)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #467)

## T-F06-08 — Crash ledger, crash-pending, safe mode
- **Refs:** REQ-F06-10, REQ-F06-11, REQ-F06-17, AC-F06-07, AC-F06-08
- **Depends:** T-F06-07
- **Files:** `crates/literaw-telemetry/src/crash.rs` (ledger), `crates/literaw-app/src/commands/diagnostics.rs` (`app_crash_list/dismiss`, event `app://crash-pending`), `app_get_state.safeMode`
- **Mô tả:** Crash ledger, crash-pending, safe mode.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LOG-003, TC-UNIT-LOG-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #500)

## T-F06-09 — `app_log_frontend` + bắt lỗi JS + rate limit
- **Refs:** REQ-F06-15, AC-F06-10
- **Depends:** T-F06-03, SPEC-F04 T-F04-08
- **Files:** `crates/literaw-app/src/commands/diagnostics.rs`, `ui/src/lib/diagnostics/frontend-log.ts`, tests
- **Mô tả:** `app_log_frontend` + bắt lỗi JS + rate limit.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-LOG-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #490)

## T-F06-10 — DiagnosticsBundle (preview, create job, giới hạn, PII scan cuối)
- **Refs:** REQ-F06-13, REQ-F06-14, AC-F06-09, `contracts/diagnostics-manifest.schema.json`
- **Depends:** T-F06-05, SPEC-F04 T-F04-06 (job)
- **Files:** `crates/literaw-telemetry/src/bundle.rs`, `crates/literaw-app/src/commands/diagnostics.rs`, tests
- **Mô tả:** DiagnosticsBundle (preview, create job, giới hạn, PII scan cuối).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LOG-004 (nội dung + PII = 0), TC-INT-LOG-005 (≤ 20 MB, ≤ 5 s)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #492)

## T-F06-11 — Dialog chẩn đoán/crash (skeleton UI) + key i18n
- **Refs:** REQ-F06-10, REQ-F06-13, spec §6
- **Depends:** T-F06-10, SPEC-F05 T-F05-06 (facade i18n), T-F05-12
- **Files:** `ui/src/lib/diagnostics/{CrashNotice.svelte,DiagnosticsDialog.svelte}`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Dialog chẩn đoán/crash (skeleton UI) + key i18n.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui (nội dung vi: i18n-translator + BA duyệt)
- **Test trước:** Vitest: không nút "Gửi" khi consent tắt; xem trước hiển thị danh sách tệp
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #516)

## T-F06-12 — Dọn dẹp log/crash khi khởi động
- **Refs:** REQ-F06-01, REQ-F06-17
- **Depends:** T-F06-03
- **Files:** `crates/literaw-telemetry/src/retention.rs`, tests
- **Mô tả:** Dọn dẹp log/crash khi khởi động.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-LOG-007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #58)

## T-F06-13 — Test không mạng khi consent tắt + PII grep toàn artefact
- **Refs:** REQ-F06-12, AC-F06-07
- **Depends:** T-F06-08, T-F06-10
- **Files:** `crates/literaw-app/tests/no_network.rs`, `tools/ci/pii-scan.ps1`
- **Mô tả:** Test không mạng khi consent tắt + PII grep toàn artefact.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-INT-LOG-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #519)

## T-F06-14 — Benchmark logging + đo RSS monitor
- **Refs:** spec §5
- **Depends:** T-F06-03, T-F06-06
- **Files:** `crates/literaw-telemetry/benches/log.rs`, `bench/idle_ram` (bổ sung đo monitor)
- **Mô tả:** Benchmark logging + đo RSS monitor.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-LOG-001, TC-PERF-LOG-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Partial (PR #91) — TC-PERF-LOG-001 đo xong nhưng info-enabled 2.59 µs > 2 µs; TC-PERF-LOG-002 (RSS monitor, `bench/idle_ram` chưa tồn tại) chưa làm, cần máy Windows

## T-F06-15 — Verification + RTM
- **Refs:** mọi AC-F06-*
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-F06-logging-crash-diagnostics/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Verification + RTM.
- **Routing:** model=sonnet · effort=low
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #534)
- **Chi phí agent (ghi sau):** tokens/thời gian
