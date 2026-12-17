---
id: TASKS-D03
spec: SPEC-D03
status: Draft
---
# Tasks — SPEC-D03

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en cho chuỗi UI; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep. Không commit khoá riêng (kể cả khoá test — khoá test sinh trong job).

Đồ thị: `01 → 02 → {03, 04, 05}`; `{03, 04} → 06 → 07 → 08`; `06 → 09`; `{07, 08} → 10`; `05 → 11`; `{08, 11} → 12 → 13`; `{10, 13} → 14`. IMP liên quan: IMP-UPD-001, IMP-PKG-004.

## T-D03-01 — Spike: `tauri-plugin-updater` trên Tauri 2.x ghim (tham số installer, khởi động lại, pubkey runtime)
- **Refs:** REQ-D03-09, REQ-D03-13, DEC-127
- **Depends:** SPEC-D01
- **Files:** `specs/features/SPEC-D03-auto-update/verification.md` (§6 ghi kết quả)
- **Mô tả:** Xác minh: đặt pubkey/endpoint/header lúc chạy qua `UpdaterBuilder`; truyền `/UPDATE` qua `installer_args`; app có tự khởi động lại sau NSIS passive; `download` + `install(bytes)` tách rời. Time-box 0,5 ngày.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** —
- **DoD:** Kết quả + phiên bản plugin ghi verification §6.
- **Trạng thái:** Todo

## T-D03-02 — Mock update server `tools/update-mock` + kịch bản
- **Refs:** REQ-D03-24, AC-D03-15, `contracts/mock-server-scenarios.md`
- **Depends:** T-D03-01
- **Files:** `tools/update-mock/Cargo.toml`, `tools/update-mock/src/*.rs`, `tools/update-mock/fixtures/*`, `Cargo.toml` (workspace member)
- **Mô tả:** HTTP server cục bộ: chọn kịch bản qua CLI/HTTP admin, ghi log request (JSONL) để test kiểm header; hỗ trợ Range, cắt kết nối ở % cấu hình, độ trễ; ký fixture bằng khoá test sinh lúc chạy.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-UPD-015 (script đối chiếu kịch bản ↔ test)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-03 — `check.rs` + `keys.rs`: request, bucket, quyết định cập nhật
- **Refs:** REQ-D03-03, REQ-D03-04, REQ-D03-05, REQ-D03-06, REQ-D03-07, REQ-D03-16, AC-D03-03, AC-D03-04, AC-D03-10, `contracts/update_types.rs`
- **Depends:** T-D03-02, SPEC-D04
- **Files:** `crates/literaw-app/src/update/{mod,check,keys}.rs`, `crates/literaw-app/tests/update_check.rs`, `packaging/updater-pubkeys/README.md`
- **Mô tả:** Theo plan §2.3; SemVer tiền phát hành theo kênh; skip/rolled_back_from; `max_major` từ D04.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-UPD-001, TC-UNIT-UPD-005, TC-UNIT-UPD-006
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-04 — Worker `update` (TS) + Vitest/Miniflare
- **Refs:** REQ-D03-19, REQ-D03-20, AC-D03-13, `contracts/update-endpoint.md`, `contracts/update-manifest.schema.json`
- **Depends:** T-D03-02
- **Files:** `workers/update/src/*.ts`, `workers/update/test/*.test.ts`, `workers/update/package.json`, `workers/update/wrangler.toml` (chỉ binding tên — D05 sở hữu tài nguyên)
- **Mô tả:** Theo plan §2.4; validate bản ghi KV bằng schema; strip trường nội bộ; đếm tổng không IP.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UPD-007, TC-UNIT-UPD-008
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-05 — `gen-latest-json.mjs` + `promote-manifest.mjs` + schema check
- **Refs:** REQ-D03-21, REQ-D03-22, `contracts/update-manifest.schema.json`
- **Depends:** T-D03-02
- **Files:** `scripts/gen-latest-json.mjs`, `scripts/promote-manifest.mjs`, `scripts/test/latest-json.test.mjs`, `packaging/update-manifest.schema.json`
- **Mô tả:** Sinh `latest.json` từ tag + `.sig` + `CHANGELOG` (mục vi/en); promote ghi KV qua API (token publish), audit JSONL; `--dry-run` cho PR.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-INT-UPD-014 (phần schema, chạy offline)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-06 — Lịch kiểm tra + lớp `net` (auto_check/Air-gapped) + IPC trạng thái
- **Refs:** REQ-D03-01, REQ-D03-02, REQ-D03-11, AC-D03-01, AC-D03-02, AC-D03-07
- **Depends:** T-D03-03, SPEC-F04
- **Files:** `crates/literaw-app/src/update/mod.rs`, `crates/literaw-app/src/commands/update.rs`, `crates/literaw-app/tests/update_schedule.rs`
- **Mô tả:** tokio interval với clock inject; chặn ở `net`; `update_get_state`, `update_check`, `update_set_channel`, `update_skip_version`; event `app://update-state`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-UPD-004, TC-INT-UPD-001, TC-INT-UPD-004, TC-INT-UPD-007
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-07 — Tải (job, Range, retry) + xác minh minisign + Authenticode
- **Refs:** REQ-D03-08, REQ-D03-09, REQ-D03-10, AC-D03-05, AC-D03-06
- **Depends:** T-D03-06
- **Files:** `crates/literaw-app/src/update/{download,verify}.rs`, `crates/literaw-app/tests/update_download.rs`, `crates/literaw-app/Cargo.toml` (`tauri-plugin-updater`, `minisign-verify`, `semver`, `windows` feature `Win32_Security_WinTrust`)
- **Mô tả:** Theo plan §2.3; giới hạn kích thước; chỉ host `dl.<domain>`; xoá tệp khi lỗi; chặn version tới lần khởi động sau.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review — đường bảo mật)
- **Test trước:** TC-UNIT-UPD-002, TC-INT-UPD-002, TC-INT-UPD-003, TC-INT-UPD-005
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; `cargo deny check` xanh.
- **Trạng thái:** Todo

## T-D03-08 — Cài đặt: hoãn theo job, flush autosave, dừng tiến trình con, `/P /UPDATE`, "Cài khi thoát"
- **Refs:** REQ-D03-12, REQ-D03-13, REQ-D03-14, AC-D03-08
- **Depends:** T-D03-07, SPEC-P13
- **Files:** `crates/literaw-app/src/update/install.rs`, `crates/literaw-app/src/commands/update.rs`, `crates/literaw-app/tests/update_install.rs`
- **Mô tả:** Hook `before_install` (P13 flush, F06 monitor, decoder pool); trạng thái Deferred; lỗi installer/UAC → giữ bản cũ + thông báo.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-UPD-011
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-09 — Portable: chỉ thông báo
- **Refs:** REQ-D03-18, AC-D03-12
- **Depends:** T-D03-06, SPEC-D01
- **Files:** `crates/literaw-app/src/update/mod.rs`, `crates/literaw-app/tests/update_portable.rs`
- **Mô tả:** Nhánh `AppPaths::portable` → trạng thái `available_portable{url}`, không tải, ẩn rollback.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-UPD-012
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-10 — Rollback cục bộ + "Có gì mới" + hook migration
- **Refs:** REQ-D03-15, REQ-D03-17, AC-D03-11, DEC-129
- **Depends:** T-D03-07, T-D03-08
- **Files:** `crates/literaw-app/src/update/{rollback,whats_new}.rs`, `crates/literaw-app/tests/update_rollback.rs`
- **Mô tả:** Theo plan §2.6; `update_rollback_info`, `update_rollback`; `last_run_version`; notes lưu khi tải.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-E2E-UPD-003 (khung), unit cho nạp/xoá kho
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-11 — Bước release: `.sig` sau Authenticode, `latest.json`, upload, promote + workflow `update-promote`
- **Refs:** REQ-D03-21, REQ-D03-22, REQ-D03-23, AC-D03-14, `contracts/ci/updater-steps.yml`
- **Depends:** T-D03-05, SPEC-D02
- **Files:** `.github/workflows/release.yml`, `.github/workflows/update-promote.yml`, `packaging/updater-pubkeys/current.pub`
- **Mô tả:** Theo contract; khoá riêng từ secret environment `production`; publish `needs: verify-signatures`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-UPD-014 (dry-run tag RC trên R2 staging), TC-INT-UPD-013
- **DoD:** DoD chung + `speclint ci-lint` xanh + gitleaks sạch.
- **Trạng thái:** Todo

## T-D03-12 — UI: thông báo, tiến trình, dialog Có gì mới/rollback, 4 control Settings + i18n
- **Refs:** REQ-D03-05, REQ-D03-12, REQ-D03-15, REQ-D03-17, spec §6
- **Depends:** T-D03-08, T-D03-11, SPEC-F05
- **Files:** `ui/src/lib/update/*.svelte`, `ui/src/lib/update/*.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Không modal, `role="status"`, focus trap dialog; tooltip 4 trường cho control lá.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** Vitest component (trạng thái → nút đúng; Deferred); `pnpm i18n:check`
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; ảnh chụp vi/en trong PR.
- **Trạng thái:** Todo

## T-D03-13 — E2E cài thật trên `windows-latest` với mock
- **Refs:** AC-D03-09, AC-D03-11, REQ-D03-24
- **Depends:** T-D03-12
- **Files:** `.github/workflows/update-e2e.yml`, `tools/installer-e2e/update-*.ps1`, `config/test.toml`
- **Mô tả:** Build 0.0.1-test và 0.0.2-test (`LITERAW_ENV=test`, khoá test sinh trong job, chứng chỉ Authenticode test); cài 0.0.1 → mock phát 0.0.2 → tự chấp nhận (feature `e2e`) → kiểm phiên bản/dữ liệu; installer lỗi; rollback offline.
- **Routing:** model=sonnet · effort=high · agent=test-writer
- **Test trước:** TC-E2E-UPD-001, TC-E2E-UPD-002, TC-E2E-UPD-003
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; chạy nightly.
- **Trạng thái:** Todo

## T-D03-14 — Sinh khoá minisign production + backup offline + ký verification (việc người)
- **Refs:** REQ-D03-23
- **Depends:** T-D03-10, T-D03-13
- **Files (phạm vi được sửa):** GitHub environment secret (không phải file); `packaging/updater-pubkeys/current.pub`, `specs/features/SPEC-D03-auto-update/verification.md`
- **Mô tả:** `tauri signer generate` trên máy offline; secret + passphrase tách người giữ; 2 bản sao mã hoá; thử khôi phục; commit pubkey.
- **Routing:** model=human · agent=— (Release Engineer + Tech Lead)
- **Test trước:** —
- **DoD:** Biên bản khôi phục khoá thử thành công; verification §1–§2 điền đủ.
- **Trạng thái:** Todo
