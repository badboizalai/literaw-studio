---
id: TASKS-D06
spec: SPEC-D06
status: Draft
---
# Tasks — SPEC-D06

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep; **không có đường nào bật telemetry/crash mặc định** (CLAUDE.md quy tắc 7).

Đồ thị: `01 → 02 → {03, 04, 05}`; `{03, 04, 05} → 06 → 07`; `05 → 08`; `{06, 08} → 09`; `{07, 09} → 10 → 11`. IMP liên quan: IMP-SEC-002, IMP-UI-018, IMP-UI-019.

## T-D06-01 — Bộ test "không PII trong payload" + mặc định tắt (test trước)
- **Refs:** REQ-D06-01, REQ-D06-07, REQ-D06-08, REQ-D06-09, AC-D06-01, AC-D06-04, AC-D06-05, `contracts/no-pii-test-plan.md`
- **Depends:** SPEC-F06 T-F06-01
- **Files:** `crates/literaw-telemetry/tests/privacy_no_pii.rs`, `crates/literaw-telemetry/tests/privacy_defaults.rs`, `crates/literaw-telemetry/tests/fixtures/pii_corpus.txt`
- **Mô tả:** Proptest 10 000 sự kiện với đầu vào PII; kiểm tĩnh schema không có chuỗi tự do; PiiGuard chặn lô có giá trị runtime; settings mặc định tắt; grep mã không `telemetry: true` mặc định. Stub `unimplemented!`.
- **Routing:** model=sonnet · effort=high · agent=test-writer (Opus review)
- **Test trước:** TC-UNIT-TEL-001, TC-UNIT-TEL-003, TC-UNIT-TEL-004, TC-UNIT-TEL-005
- **DoD:** DoD chung (đầu tệp) + test biên dịch, đỏ có chủ đích.
- **Trạng thái:** Todo

## T-D06-02 — Danh mục sự kiện v1 (enum Rust) + sinh schema + kiểm khớp contract
- **Refs:** REQ-D06-07, AC-D06-04, `contracts/telemetry-event.schema.json`
- **Depends:** T-D06-01
- **Files:** `crates/literaw-telemetry/src/privacy/{mod.rs,catalog.rs}`, `crates/literaw-telemetry/build.rs` (sinh `ToolId` từ `locales/vi.json` tool-leaf), `tools/gen-schema` (thêm target)
- **Mô tả:** Enum `Event`, bucket, `ToolId`, `PresetId`, `CameraMake`; `schemars` → so khớp contract trong CI.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-TEL-003, TC-UNIT-TEL-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D06-03 — ConsentStore + consent-log + policy_version
- **Refs:** REQ-D06-01, REQ-D06-04, REQ-D06-06, AC-D06-02, `contracts/consent-record.schema.json`
- **Depends:** T-D06-02
- **Files:** `crates/literaw-telemetry/src/privacy/consent.rs`, tests
- **Mô tả:** Ghi nguyên tử; log JSONL append; major tăng → reset.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-TEL-001, TC-UNIT-TEL-002
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D06-04 — PiiGuard + TelemetryId
- **Refs:** REQ-D06-09, REQ-D06-10, AC-D06-05, AC-D06-06
- **Depends:** T-D06-02
- **Files:** `crates/literaw-telemetry/src/privacy/{guard.rs,id.rs}`, tests
- **Mô tả:** Mẫu F06 + Aho-Corasick giá trị runtime; UUIDv4 xoay 90 ngày (clock trait).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-TEL-005, TC-UNIT-TEL-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D06-05 — Outbox + `track()` nhánh sớm
- **Refs:** REQ-D06-02, REQ-D06-05, REQ-D06-07, REQ-D06-11, AC-D06-03
- **Depends:** T-D06-02
- **Files:** `crates/literaw-telemetry/src/privacy/outbox.rs`, `crates/literaw-telemetry/benches/track.rs`, tests
- **Mô tả:** Không khởi tạo gì khi tắt; JSONL ≤ 200, bỏ cũ nhất; purge theo purpose ≤ 1 s.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-TEL-001, TC-INT-TEL-002 (phần outbox)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D06-06 — Scheduler gửi + net + Air-gapped + endpoint vắng + commands `priv_*`
- **Refs:** REQ-D06-02, REQ-D06-05, REQ-D06-11, REQ-D06-12, REQ-D06-17, REQ-D06-18, REQ-D06-19, AC-D06-03, AC-D06-07, AC-D06-10, AC-D06-11
- **Depends:** T-D06-03, T-D06-04, T-D06-05, SPEC-F04 T-F04-04
- **Files:** `crates/literaw-app/src/privacy/{mod.rs,scheduler.rs,commands.rs}`, `crates/literaw-app/tests/privacy_net.rs`
- **Mô tả:** Lô ≤ 1/giờ gzip, hủy request khi rút đồng ý, `priv_get_consent/set_consent/preview_outbox/get_catalog/reset_id/delete_my_data`, event `app://privacy-changed`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-TEL-001, TC-INT-TEL-002, TC-INT-TEL-003, TC-INT-TEL-006, TC-INT-TEL-007
- **DoD:** DoD chung (đầu tệp) + chạy trên `windows-latest` với proxy đếm.
- **Trạng thái:** Todo

## T-D06-07 — CrashUploader (Sentry envelope) + tín hiệu phiên + `priv_crash_send`
- **Refs:** REQ-D06-13, REQ-D06-14, REQ-D06-15, REQ-D06-16, AC-D06-08, AC-D06-09
- **Depends:** T-D06-06, SPEC-F06 T-F06-08
- **Files:** `crates/literaw-telemetry/src/privacy/crash_upload.rs`, `crates/literaw-app/src/privacy/crash.rs`, `crates/literaw-app/tests/privacy_crash.rs`
- **Mô tả:** `sentry` `default-features=false`; envelope event (+ attachment khi tick); ≤ 5 MB; context allowlist; phiên không ID.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-TEL-004, TC-INT-TEL-005
- **DoD:** DoD chung (đầu tệp) + `cargo deny check` xanh.
- **Trạng thái:** Todo

## T-D06-08 — Văn bản đồng ý/chính sách vi/en (key) + kiểm nội dung pháp lý
- **Refs:** REQ-D06-20, AC-D06-12, spec §6
- **Depends:** SPEC-F05 T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `crates/literaw-telemetry/tests/privacy_locale.rs`
- **Mô tả:** Bản nháp nội dung theo `contracts/no-pii-test-plan.md` §4 (danh sách gửi/không gửi); trích Luật 91/2025/QH15 + NĐ 356/2025; Legal duyệt trước Beta.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (BA + Legal duyệt)
- **Test trước:** TC-UNIT-TEL-007
- **DoD:** DoD chung (đầu tệp) + `pnpm i18n:check` xanh.
- **Trạng thái:** Todo

## T-D06-09 — UI: ConsentDialog (sau wizard), Cài đặt → Quyền riêng tư, trang Minh bạch dữ liệu
- **Refs:** REQ-D06-03, REQ-D06-12, REQ-D06-17, REQ-D06-19, AC-D06-02, AC-D06-10, spec §6
- **Depends:** T-D06-06, T-D06-08, SPEC-F05 T-F05-12
- **Files:** `ui/src/lib/privacy/{ConsentDialog.svelte,PrivacySettings.svelte,TransparencyPage.svelte}`, `ui/tests/privacy/*.test.ts`
- **Mô tả:** Không tick sẵn, nút ngang hàng, Esc = Để sau; hook sau U07 qua điểm mở rộng wizard (không thêm bước); liên kết "Bật báo lỗi…" trong CrashNotice F06.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** Vitest: không tick sẵn; ẩn công tắc khi endpoint vắng
- **DoD:** DoD chung (đầu tệp) + a11y (axe) 0 lỗi nghiêm trọng.
- **Trạng thái:** Todo

## T-D06-10 — E2E: đồng ý lần đầu, minh bạch dữ liệu, 0 kết nối khi tắt
- **Refs:** AC-D06-01, AC-D06-02, AC-D06-10
- **Depends:** T-D06-07, T-D06-09
- **Files:** `ui/e2e/privacy.spec.ts`, `tools/ci/net-proxy-count.ps1`
- **Mô tả:** tauri-driver + proxy ghi; kịch bản bỏ qua/đồng ý/rút.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-TEL-001, TC-E2E-TEL-002
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Todo

## T-D06-11 — Privacy review + verification + RTM
- **Refs:** mọi AC-D06-*
- **Depends:** T-D06-10
- **Files:** `specs/features/SPEC-D06-telemetry-privacy/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Bắt payload thật trên staging (crash + telemetry nếu bật), Legal/TL duyệt; điền verification; đóng câu hỏi mở bằng DEC.
- **Routing:** model=human · effort=medium · agent=reviewer + Legal
- **DoD:** DoD chung (đầu tệp) + chữ ký Legal.
- **Trạng thái:** Todo
- **Chi phí agent (ghi sau):** tokens/thời gian
