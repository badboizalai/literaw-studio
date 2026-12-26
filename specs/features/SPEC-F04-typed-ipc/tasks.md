---
id: TASKS-F04
spec: SPEC-F04
status: Draft
---
# Tasks — SPEC-F04

Định dạng mỗi task (1 task = 1 PR nhỏ, ≤ 1 ngày agent, ≤ ~400 dòng diff). Routing theo `01_SDD_METHODOLOGY §7.2`; leo thang lên Opus nếu fail 2 lần. **DoD chung** (áp cho mọi task, task ghi thêm nếu có):
- [ ] Code + test xanh (`cargo nextest run -p literaw-app` / `pnpm test`)
- [ ] `cargo fmt`, `clippy -D warnings`, ESLint/svelte-check sạch
- [ ] i18n vi+en (nếu có chuỗi), không chuỗi hardcode
- [ ] RTM + `verification.md` (dòng AC liên quan) cập nhật
- [ ] Không sửa spec Approved; chỉ sửa file trong `Files`
- [ ] Benchmark trong budget (nếu liên quan)

Đồ thị: `01 → 02 → 03 → 04 → {05, 06, 07, 09, 10, 11, 12} ; 04 → 08 ; {06} → 13 ; tất cả → 14`

## T-F04-01 — Spike tauri-specta rc (timebox 1 ngày, không merge)
- **Refs:** REQ-F04-01, REQ-F04-06, REQ-F04-12, Q-F04-04
- **Depends:** SPEC-F00 (workspace)
- **Files:** `spike/f04-specta/**` (nhánh riêng)
- **Mô tả:** Dựng Tauri 2 (ghim `"2"`) + tauri-specta/specta rc theo BOM; thử: tên event `dev://x`; `Channel<InvokeResponseBody>` trong bindings; `u64` với `BigIntExportBehavior::Fail`; `catch_unwind` cho async command; lỗi deserialize tham số trả về dạng gì. Ghi kết quả vào `verification.md §6`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** n/a (spike) — báo cáo có ảnh chụp bindings sinh ra
- **DoD:** báo cáo 5 câu hỏi có câu trả lời; cập nhật Q-F04-04; phiên bản rc ghim cụ thể
- **Trạng thái:** Done (nhánh `spike/f04-specta`, CHG-010)

## T-F04-02 — ErrorCode, IpcError, ánh xạ CoreError
- **Refs:** REQ-F04-03, REQ-F04-05, AC-F04-02, AC-F04-04, IMP-FND-008, IMP-I18N-005
- **Depends:** T-F04-01
- **Files:** `crates/literaw-app/src/ipc/error.rs`, `crates/literaw-app/src/ipc/mod.rs`, `specs/features/SPEC-F04-typed-ipc/contracts/error-codes.json`, `deny.toml` (thêm crate nền vào allowlist nếu cần), `crates/literaw-core/src/error.rs` (bổ sung: CoreError chưa có chủ)
- **Mô tả:** Hiện thực enum + `message_key()` tự suy; `From<CoreError>` một chỗ; test so `ErrorCode::ALL` với `error-codes.json`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IPC-001 (mỗi biến thể CoreError → code đúng; messageKey khớp regex `^common\.error\.[a-z0-9_]+$`), TC-UNIT-RAW-004 (lỗi LibRaw → enum có key)
- **DoD:** DoD chung + `cargo deny check` xanh
- **Trạng thái:** Done (PR #14) — TC-UNIT-RAW-004 chuyển sang T-P01-01 (RawError chưa tồn tại)

## T-F04-03 — `ipc_guard`: bắt panic, span, giới hạn payload
- **Refs:** REQ-F04-04, REQ-F04-08, REQ-F04-09, REQ-F04-19, AC-F04-03, AC-F04-15
- **Depends:** T-F04-02, SPEC-F06 T-F06-03 (subscriber; có thể mock)
- **Files:** `crates/literaw-app/src/ipc/guard.rs`, `crates/literaw-app/tests/ipc_guard.rs`
- **Mô tả:** Wrapper async với `catch_unwind` (bắt buộc cho mọi command vì Tauri không bắt panic async — CHG-010), đo ms, kiểm kích thước JSON (debug_assert/warn), span `ipc.command`. Đưa `IpcError.detail` của `CoreError::Other`/`Schema` qua `literaw_telemetry::redact_text` (đã merge PR #11).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review: unwind safety)
- **Test trước:** TC-UNIT-IPC-002 (handler panic → E_UNKNOWN, app tiếp tục), TC-UNIT-IPC-007 (span có trường ms/bytes)
- **DoD:** DoD chung + bench TC-PERF-IPC-002 ≤ 20 µs
- **Trạng thái:** Done (PR #75)

## T-F04-04 — Builder tauri-specta + `gen-contracts` + CI diff
- **Refs:** REQ-F04-01, REQ-F04-02, REQ-F04-06, AC-F04-01, AC-F04-05, IMP-UI-004
- **Depends:** T-F04-02
- **Files:** `crates/literaw-app/src/ipc/mod.rs`, `tools/gen-contracts/**`, `ui/src/lib/ipc/bindings.ts` (@generated), `.github/workflows/ci.yml` (job `contracts`)
- **Mô tả:** `builder()` + bin xuất `bindings.ts` và `ipc-schema.json`; ghim `tauri = "2"` (2.13.1), `tauri-specta = "=2.0.0-rc.30"`, `specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"`; BigInt = default Fail (không còn `BigIntExportBehavior`, cấm gọi `dangerously_cast_bigints_to_number()`); không dùng `#[specta::specta]`; đặt command trong module `ipc::commands`; chốt `ErrorHandlingMode::Result` vs `Throw`; job CI chạy gen + `git diff --exit-code` (Linux CI cài `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev` — CHG-010).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IPC-002 (diff = 0), TC-UNIT-IPC-003 (không bigint), TC-INT-IPC-001 (snapshot insta `ipc-schema.json`)
- **DoD:** DoD chung + job CI chạy < 10 s sau build
- **Trạng thái:** Done (PR #22)

## T-F04-05 — Event có kiểu + version per session
- **Refs:** REQ-F04-07, REQ-F04-08, AC-F04-06, AC-F04-07
- **Depends:** T-F04-04
- **Files:** `crates/literaw-app/src/ipc/events.rs`, `crates/literaw-app/tests/event_size.rs`
- **Mô tả:** Khai báo các event khung (`DevParamsChanged`, `DevDegraded`, `SettingsChanged`, `AppLocaleChanged`); helper `emit_checked()` kiểm ≤ 16 KB; test kích thước cho mọi event đăng ký (sinh payload lớn nhất hợp lệ).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IPC-006 (phần event size), TC-UNIT-IPC-005 (version tăng đơn điệu)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #34)

## T-F04-06 — Khung Job: registry, handle, terminal guarantee, `job_cancel`
- **Refs:** REQ-F04-10, REQ-F04-11, REQ-F04-21, AC-F04-08, AC-F04-09, AC-F04-16
- **Depends:** T-F04-04
- **Files:** `crates/literaw-app/src/ipc/jobs.rs`, `crates/literaw-app/src/commands/job.rs`, `crates/literaw-app/tests/jobs.rs`
- **Mô tả:** `JobRegistry` (Mutex<HashMap>), `JobHandle` với Drop phát `job://failed`, throttle progress 10/s, `job_cancel` qua `CancellationToken`. CHG-008/009: thêm `JobState` (`queued|running|paused|…`), `JobKind` mới, `job://paused`, `job://queue-changed`, mã lỗi `E_CONSENT_REQUIRED`/`E_INVALID_STATE`/`E_TIMEOUT` (REQ-F04-21, AC-F04-16).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-IPC-005 (100 job ngẫu nhiên: đúng 1 terminal), TC-INT-IPC-007 (job giả lập tile 50 ms → hủy ≤ 200 ms), TC-INT-IPC-013 (queued/paused/queue-changed, terminal vẫn đúng 1)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #54)

## T-F04-07 — Khung nhị phân (Rust + TS parser)
- **Refs:** REQ-F04-12, AC-F04-07
- **Depends:** T-F04-04
- **Files:** `crates/literaw-app/src/ipc/frames.rs`, `ui/src/lib/ipc/frames.ts`, `ui/src/lib/ipc/frames.test.ts`
- **Mô tả:** `FrameHeader` encode/decode theo `contracts/binary-frames.md`; dùng newtype `Bin` (`IpcResponse` + `#[specta(transparent)]` + `#[specta(type = Any)]`, CHG-010) cho `Channel<Bin>` (tham số top-level); command demo `dev_debug_histogram_stream` (build test) gửi khung HISTOGRAM.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IPC-006 (proptest round-trip, khung hỏng → None ở Rust và TS)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #39)

## T-F04-08 — Client TS: unwrap, LiteRawError, VersionGate, throttleLatest, mock
- **Refs:** REQ-F04-07, REQ-F04-17, REQ-F04-18, AC-F04-06, AC-F04-13, AC-F04-14, IMP-UI-004
- **Depends:** T-F04-04, SPEC-F05 T-F05-06 (facade `t`; có thể stub)
- **Files:** `ui/src/lib/ipc/client.ts`, `ui/src/lib/ipc/mock.ts`, `ui/src/lib/ipc/*.test.ts`
- **Mô tả:** Theo `contracts/bindings.sketch.ts` phần client; `normalizeError` ánh xạ lỗi deserialize chuỗi thuần từ Tauri sang `IpcError` mã `E_INVALID_ARG` (CHG-010).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-002 (rAF giả: 1000 lời gọi → ≤ số frame, giá trị cuối được gửi), TC-UNIT-UI-004 (VersionGate), TC-UNIT-IPC-005
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #189)

## T-F04-09 — Capability allowlist + audit
- **Refs:** REQ-F04-14, AC-F04-11, IMP-SEC-001
- **Depends:** T-F04-04
- **Files:** `src-tauri/capabilities/main.json`, `src-tauri/build.rs` (app manifest commands), `tools/capability-audit/**`
- **Mô tả:** Sinh danh sách permission từ `collect_commands!`; script audit fail nếu có `fs:default`, `shell:*` hoặc command ngoài allowlist.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IPC-009
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #45)

## T-F04-10 — Handshake `apiVersion`, `app_get_state`, resync sau reload
- **Refs:** REQ-F04-13, REQ-F04-15, REQ-F04-20, AC-F04-10, AC-F04-12
- **Depends:** T-F04-05, T-F04-08
- **Files:** `crates/literaw-app/src/ipc/version.rs`, `ui/src/lib/ipc/bootstrap.ts`, `docs/07-engineering/05_API_CONTRACTS.md` (bổ sung Q-F04-03)
- **Mô tả:** `app_ping`, `app_get_info.apiVersion`, `app_get_state`; UI bootstrap kiểm tương thích; resync session sau reload; script so `ipc-schema.json` để nhắc bump minor.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-INT-IPC-010, TC-INT-IPC-011, TC-UNIT-IPC-007 (bump check)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #198)

## T-F04-11 — Contract test: mọi ErrorCode có key vi/en
- **Refs:** REQ-F04-05, AC-F04-04
- **Depends:** T-F04-02, SPEC-F05 T-F05-02
- **Files:** `tools/i18n-check/src/rules/error-keys.ts`, `locales/vi.json`, `locales/en.json` (thêm/đổi `common.error.*` theo bảng)
- **Mô tả:** Rule đọc `error-codes.json` (do gen-contracts xuất) và kiểm key; thêm key mới vi (nội dung nháp do BA duyệt) + en.
- **Routing:** model=haiku · effort=low · agent=test-writer (nội dung vi do i18n-translator, Opus review thuật ngữ)
- **Test trước:** TC-UNIT-IPC-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #27)

## T-F04-12 — Property test tham số sai kiểu/ngoài khoảng
- **Refs:** REQ-F04-16, AC-F04-02
- **Depends:** T-F04-03, SPEC-P02 T-P02-05 (để có command thật; trước đó dùng command demo)
- **Files:** `crates/literaw-app/tests/ipc_invalid_args.rs`
- **Mô tả:** proptest sinh `serde_json::Value` ngẫu nhiên → đi qua lớp deserialize + guard → chỉ `Ok` hoặc `Err(E_INVALID_ARG)`; không panic.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-INT-IPC-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #471)

## T-F04-13 — Benchmark IPC (Windows CI)
- **Refs:** §5 spec, AC-F04-07
- **Depends:** T-F04-06, T-F04-07
- **Files:** `crates/literaw-app/benches/ipc_guard.rs`, `ui/bench/ipc-roundtrip.ts`, `.github/workflows/nightly-bench.yml`
- **Mô tả:** Đo round-trip `app_ping`, overhead guard, Channel 4 MB; xuất JSON cho dashboard (IMP-FND-009).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-IPC-001, TC-PERF-IPC-002, TC-PERF-IPC-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Partial (PR #89): TC-PERF-IPC-002 và -003 đã đo trên Windows; TC-PERF-IPC-001 chưa đo (cần harness webview)

## T-F04-14 — Tổng hợp verification + RTM
- **Refs:** tất cả AC-F04-*
- **Depends:** T-F04-02…13 (TC-INT-IPC-012 do SPEC-P13 T-P13-17 đảm nhiệm)
- **Files:** `specs/features/SPEC-F04-typed-ipc/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Tổng hợp verification + RTM.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #PENDING)
- **Chi phí agent (ghi sau):** tokens/thời gian
