---
id: TASKS-D03
spec: SPEC-D03
status: Active
---
# Tasks — SPEC-D03

1 task = 1 PR. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; i18n vi+en cho chuỗi UI (kèm `pnpm i18n:check`); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep; với PR thêm lệnh/event IPC, cập nhật `API_VERSION`/`SNAPSHOT`/`UI_API_VERSION`/`gen-contracts`/`capability-audit`. Không commit khoá riêng (kể cả khoá test — khoá test sinh trong job).

Đồ thị: `01 → 02 → {03, 04, 05}`; `03 → 06 → {07, 09}`; `07 → 08 → 10`; `{06, 08, 09, 10} → 12`; `05 → 11`; `{11, 12} → 13`; `{10, 13} → 14`. IMP liên quan: IMP-UPD-001, IMP-PKG-004.

## T-D03-01 — Spike: `tauri-plugin-updater` trên Tauri 2.x ghim (tham số installer, khởi động lại, pubkey runtime)
- **Refs:** REQ-D03-09, REQ-D03-13, DEC-127
- **Depends:** T-D01-05, T-D01-07
- **Files:** `specs/features/SPEC-D03-auto-update/verification.md` (§6 ghi kết quả)
- **Mô tả:** Xác minh trên bản Tauri 2.x đã ghim: đặt pubkey/endpoint/header lúc chạy qua `UpdaterBuilder`; truyền `/P /UPDATE` qua `installer_args`; hành vi tự khởi động lại sau NSIS passive; tách rời `download` và `install(bytes)`. Không thêm dependency vào app trong bước spike.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** Kịch bản kiểm thử spike tối thiểu (đặt pubkey/endpoint/header runtime, truyền `/P /UPDATE`, tách `download`/`install` trên mock cục bộ) ghi trước vào `verification.md` §6
- **DoD:** Kết quả + phiên bản plugin ghi `verification.md` §6.
- **Trạng thái:** Done (PR #795)

## T-D03-02 — Mock update server `tools/update-mock` + kịch bản
- **Refs:** REQ-D03-24, AC-D03-15, `contracts/mock-server-scenarios.md`
- **Depends:** T-D03-01
- **Files:** `tools/update-mock/Cargo.toml`, `tools/update-mock/src/*.rs`, `tools/update-mock/fixtures/*`, `tools/update-mock/check-coverage.mjs`, `Cargo.toml` (workspace member)
- **Mô tả:** HTTP server cục bộ tái dùng `tokio` + `hyper` đã có trong `Cargo.lock` (chỉ dev/test): chọn kịch bản qua CLI/HTTP admin (`POST /__admin/scenario`), ghi log request (JSONL) để test kiểm header; hỗ trợ `Range`, cắt kết nối TCP ở % cấu hình, độ trễ; ký fixture bằng khoá test sinh lúc chạy.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-UPD-015 (`tools/update-mock/check-coverage.mjs` đối chiếu kịch bản ↔ test) và unit test cho `Range` / cắt 40 %
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; `cargo deny check` xanh.
- **Trạng thái:** Done (PR #801)

## T-D03-03 — `check.rs` + `keys.rs` + `state.rs`: request, bucket, quyết định cập nhật
- **Refs:** REQ-D03-03, REQ-D03-04, REQ-D03-05, REQ-D03-06, REQ-D03-07, REQ-D03-16, AC-D03-03, AC-D03-04, AC-D03-10, `contracts/update_types.rs`
- **Depends:** T-D03-02, T-D01-04, T-U09-02
- **Files:** `crates/literaw-app/src/update/{mod,check,keys,state}.rs`, `crates/literaw-app/tests/update_check.rs`, `packaging/updater-pubkeys/README.md`
- **Mô tả:** Theo plan §2.3 và `contracts/update_types.rs`: SemVer tiền phát hành theo kênh; `updates/state.json` cục bộ cho `install_uuid`/`last_run_version`/`rolled_back_from` (không lưu trong `settings.json`); `updates.{auto_check,channel,skipped_versions}` đọc từ `SettingsStore`; trait `LicenseMajorLimit` (mặc định `None`, D04 nối khi sẵn sàng).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-UPD-001, TC-UNIT-UPD-005, TC-UNIT-UPD-006
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #818)

## T-D03-04 — Worker `update` (TS) + Vitest/Miniflare
- **Refs:** REQ-D03-19, REQ-D03-20, AC-D03-13, `contracts/update-endpoint.md`, `contracts/update-manifest.schema.json`
- **Depends:** T-D03-02
- **Files:** `workers/update/src/*.ts`, `workers/update/test/*.test.ts`, `workers/update/package.json`, `workers/update/wrangler.toml` (chỉ binding tên — D05 sở hữu tài nguyên)
- **Mô tả:** Theo plan §2.4: validate bản ghi KV bằng schema; strip trường nội bộ; trả `Cache-Control: public, max-age=60` + `Vary: X-Install-Bucket`; bucket thiếu/sai → 99; đếm tổng không IP/bucket/User-Agent.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UPD-007, TC-UNIT-UPD-008
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-05 — `gen-latest-json.mjs` + `promote-manifest.mjs` + schema check
- **Refs:** REQ-D03-21, REQ-D03-22, `contracts/update-manifest.schema.json`
- **Depends:** T-D03-02
- **Files:** `scripts/gen-latest-json.mjs`, `scripts/promote-manifest.mjs`, `scripts/test/latest-json.test.mjs`, `packaging/update-manifest.schema.json`
- **Mô tả:** Sinh `latest.json` từ tag + `.sig` + `CHANGELOG` (mục vi/en); promote ghi KV qua API (token publish), ghi audit JSONL; hỗ trợ `--dry-run` cho PR.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-INT-UPD-014 (phần schema và promote `--dry-run`, chạy offline)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #809)

## T-D03-06 — Lịch kiểm tra + cổng `net::update` (auto_check/Air-gapped) + IPC trạng thái
- **Refs:** REQ-D03-01, REQ-D03-02, REQ-D03-11, AC-D03-01, AC-D03-02, AC-D03-07
- **Depends:** T-D03-03, T-F04-04, T-F04-06, T-F04-09, T-U09-02
- **Files:** `crates/literaw-app/src/net/{mod,update}.rs`, `crates/literaw-app/src/update/mod.rs`, `crates/literaw-app/src/commands/{mod,update}.rs`, `crates/literaw-app/src/ipc/{mod,events,version}.rs`, `crates/literaw-app/build.rs`, `crates/literaw-app/capabilities/main.json`, `crates/literaw-app/tests/{update_schedule,event_size}.rs`, `ui/src/lib/ipc/{bindings.ts,client.ts}`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json`
- **Mô tả:** tokio interval với clock inject; chặn Air-gapped/`auto_check=false` trong `net::update` qua `SettingsStore::subscribe`; đăng ký lệnh `update_get_state`, `update_check`, `update_download`, `update_install`, `update_skip_version`, `update_set_channel`, `update_rollback_info`, `update_rollback` (qua `ipc_guard`, không cấp `updater:default` cho webview) và event `app://update-state` (≤ 16 KB, `REGISTERED_EVENT_NAMES`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-UPD-004, TC-INT-UPD-001, TC-INT-UPD-004, TC-INT-UPD-007
- **DoD:** DoD chung + các test ở mục "Test trước" xanh + `event_size`, `gen-contracts`, `capability-audit` xanh.
- **Trạng thái:** Todo

## T-D03-07 — Tải (job `JobKind::Download`, Range, retry) + xác minh minisign + Authenticode
- **Refs:** REQ-D03-08, REQ-D03-09, REQ-D03-10, AC-D03-05, AC-D03-06
- **Depends:** T-D03-06, T-D01-04
- **Files:** `crates/literaw-app/src/net/update.rs`, `crates/literaw-app/src/update/{download,verify}.rs`, `crates/literaw-app/tests/update_download.rs`, `crates/literaw-app/Cargo.toml` (`tauri-plugin-updater` 2.x, `minisign-verify`, `semver`, `windows` feature `Win32_Security_WinTrust`)
- **Mô tả:** Theo plan §2.3: tải bằng khung job F04 (`JobKind::Download`), Range + retry 5/30/120 s, giới hạn kích thước (`size` và ≤ 2 × installer hiện hành), chỉ host `dl.<domain>` (hoặc `127.0.0.1` khi `LITERAW_ENV=test`), xác minh minisign + `WinVerifyTrust`, xoá tệp khi lỗi và trả `E_UPDATE_SIGNATURE{reason}` + chặn version tới lần khởi động sau.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review — đường bảo mật)
- **Test trước:** TC-UNIT-UPD-002, TC-INT-UPD-002, TC-INT-UPD-003, TC-INT-UPD-005
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; `cargo deny check` xanh.
- **Trạng thái:** Todo

## T-D03-08 — Cài đặt: hoãn theo job, flush autosave, dừng tiến trình con, `/P /UPDATE`, "Cài khi thoát"
- **Refs:** REQ-D03-12, REQ-D03-13, REQ-D03-14, AC-D03-08
- **Depends:** T-D03-07, T-P13-06, T-F06-06, T-D01-07
- **Files:** `crates/literaw-app/src/update/install.rs`, `crates/literaw-app/src/commands/update.rs`, `crates/literaw-app/src/main.rs`, `crates/literaw-app/tests/update_install.rs`
- **Mô tả:** Hook `BeforeInstallHook` (`SidecarWriter` flush P13, dừng `--crash-monitor` F06, dừng `--thumb-decoder` pool); trạng thái `Deferred` khi có job export/batch/tải model hoặc chỉnh sửa chưa ghi; lỗi installer/UAC → giữ bản cũ + `E_PERMISSION`/`E_UNKNOWN` + thông báo.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-UPD-011
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-09 — Portable: chỉ thông báo
- **Refs:** REQ-D03-18, AC-D03-12
- **Depends:** T-D03-06, T-D01-04
- **Files:** `crates/literaw-app/src/update/mod.rs`, `crates/literaw-app/tests/update_portable.rs`
- **Mô tả:** Nhánh `AppPaths::portable` → trạng thái `AvailablePortable{version, notes, downloadPage}`, không tải installer, ẩn rollback.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-UPD-012
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-10 — Rollback cục bộ + "Có gì mới" + hook migration
- **Refs:** REQ-D03-15, REQ-D03-17, AC-D03-11, DEC-129
- **Depends:** T-D03-08, T-P13-03
- **Files:** `crates/literaw-app/src/update/{rollback,whats_new}.rs`, `crates/literaw-app/tests/update_rollback.rs`
- **Mô tả:** Theo plan §2.6: lưu installer đã xác minh từ `updates/pending/` sang `updates/previous/` khi nâng cấp qua updater (tối đa 1 bản); `update_rollback_info`, `update_rollback` (kiểm sha256 + Authenticode → ghi `rolled_back_from` → `/P /UPDATE /ROLLBACK`); `last_run_version` + `VersionChangeHook` + notes lưu khi tải.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-E2E-UPD-003 (khung), unit cho nạp/xoá kho `previous/`, xác minh lỗi và trạng thái kho trống
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D03-11 — Bước release: `.sig` sau Authenticode, `latest.json`, upload, promote + workflow `update-promote`
- **Refs:** REQ-D03-21, REQ-D03-22, REQ-D03-23, AC-D03-14, `contracts/ci/updater-steps.yml`
- **Depends:** T-D03-05, T-D01-10, T-D02-06
- **Files:** `.github/workflows/release.yml`, `.github/workflows/update-promote.yml`, `packaging/updater-pubkeys/current.pub`
- **Mô tả:** Theo contract `updater-steps.yml`: thêm bước `.sig` (sau Authenticode, trước `SHA256SUMS.txt`) và `latest.json` vào `build`, thêm job `publish` (`needs: [build, verify-signatures]`, tải artefact `installer-build`), giữ nguyên job `models` hiện hữu; thêm workflow `update-promote.yml` với environment `production`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-UPD-014 (dry-run tag RC trên R2 staging), TC-INT-UPD-013
- **DoD:** DoD chung + `speclint ci-lint` xanh + gitleaks sạch.
- **Trạng thái:** Todo

## T-D03-12 — UI: thông báo, tiến trình, dialog Có gì mới/rollback, mục Settings Cập nhật + i18n & guide
- **Refs:** REQ-D03-05, REQ-D03-12, REQ-D03-15, REQ-D03-17, spec §6
- **Depends:** T-D03-06, T-D03-08, T-D03-09, T-D03-10, T-F05-06, T-U09-03
- **Files:** `ui/src/lib/update/*.svelte`, `ui/src/lib/update/*.test.ts`, `ui/src/lib/settings/sections/Updates.svelte`, `ui/src/lib/settings/registry.ts`, `locales/vi.json`, `locales/en.json`, `ui/src/lib/i18n/keys.gen.ts`, `docs/05-ux/user-guide/vi/12-cau-hoi-thuong-gap.md`, `docs/05-ux/user-guide/en/12-cau-hoi-thuong-gap.md`
- **Mô tả:** Banner không modal (`role="status"`), focus trap dialog Có gì mới/rollback (nạp lười `import()` giữ ngân sách entry JS ≤ 250 KB gzip); đăng ký mục `updates` (`order: 90`) vào `SettingsRegistry` với 4 control tool-leaf (`common.settings.update_*`), key `common.update.*` (gồm `unsigned_warning`) và `common.settings.section.updates`; thêm 3 heading anchor vào `12-cau-hoi-thuong-gap.md` (vi/en).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** Vitest component (trạng thái → nút đúng; `Deferred`; portable ẩn rollback; kho trống vô hiệu rollback); `pnpm i18n:check`; kiểm ngân sách bundle shell
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; ảnh chụp vi/en trong PR.
- **Trạng thái:** Todo

## T-D03-13 — E2E cài thật trên `windows-latest` với mock
- **Refs:** AC-D03-09, AC-D03-11, REQ-D03-24
- **Depends:** T-D03-11, T-D03-12, T-D01-12, T-D02-05
- **Files:** `.github/workflows/update-e2e.yml`, `tools/installer-e2e/update-*.ps1`, `config/test.toml`, `tools/ci/check-release-features.sh`
- **Mô tả:** Build 0.0.1-test và 0.0.2-test (`LITERAW_ENV=test`, khoá test sinh trong job, chứng chỉ Authenticode test); bảo đảm `check-release-features.sh` chặn build `LITERAW_ENV=test` trên tag; cài 0.0.1 → mock phát 0.0.2 → tự chấp nhận (feature `e2e`) → kiểm phiên bản/dữ liệu; installer lỗi; rollback offline.
- **Routing:** model=sonnet · effort=high · agent=test-writer
- **Test trước:** TC-E2E-UPD-001, TC-E2E-UPD-002, TC-E2E-UPD-003
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; chạy nightly.
- **Trạng thái:** Todo

## T-D03-14 — Sinh khoá minisign production + backup offline + ký verification (việc người)
- **Refs:** REQ-D03-23
- **Depends:** T-D03-10, T-D03-13
- **Files:** `packaging/updater-pubkeys/current.pub`, `specs/features/SPEC-D03-auto-update/verification.md` (cùng GitHub environment secret `production` ngoài repo)
- **Mô tả:** `tauri signer generate` trên máy offline; secret + passphrase tách người giữ; 2 bản sao mã hoá; thử khôi phục; commit pubkey.
- **Routing:** model=human · effort=medium · agent=— (Release Engineer + Tech Lead)
- **Test trước:** Checklist kiểm khôi phục khoá thử từ 2 bản sao mã hoá + lệnh `minisign -Vm` xác minh pubkey commit trước khi kích hoạt secret
- **DoD:** Biên bản khôi phục khoá thử thành công; `verification.md` §1–§2 điền đủ và ký duyệt.
- **Trạng thái:** Todo
