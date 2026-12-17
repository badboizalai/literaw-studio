---
id: TASKS-D01
spec: SPEC-D01
status: Draft
---
# Tasks — SPEC-D01

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; chuỗi người dùng qua key i18n (vi + en cùng PR); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep. Job CI Windows chỉ được coi là xanh khi chạy trên `windows-latest` thật (không mô phỏng trên WSL).

Đồ thị: `01 → {02, 03, 04}`; `02 → 05 → 06`; `{03, 04} → 07 → 08`; `05 → 09`; `{06, 08, 09} → 10 → 11`; `{06, 08} → 12`; `{10, 11, 12} → 13`. IMP liên quan: IMP-FND-003, IMP-PKG-001, IMP-PKG-002, IMP-PKG-005, IMP-PKG-006.

## T-D01-01 — Spike hook NSIS trên Tauri 2.x đã ghim + manifest tệp
- **Refs:** REQ-D01-04, REQ-D01-10, `contracts/bundle-manifest.json`, `contracts/installer-hooks.nsh`
- **Depends:** SPEC-F00, SPEC-F01
- **Files:** `crates/literaw-app/installer/hooks.nsh` (khung), `packaging/bundle-manifest.json`, `packaging/bundle-manifest.schema.json`, `specs/features/SPEC-D01-nsis-installer-portable/verification.md` (§6 ghi kết quả spike)
- **Mô tả:** Xác minh macro `NSIS_HOOK_*`, `SHCTX`, `LangString` với phiên bản Tauri ghim (02_PACKAGING §3 "cần xác minh"); chép manifest từ contract, kiểm schema bằng `ajv` trong `pnpm test`. Time-box 0,5 ngày; kết quả ghi `verification.md` §6.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** schema validate manifest (một phần TC-INT-PKG-002)
- **DoD:** DoD chung + ghi chú spike (hoạt động/không) trong verification.
- **Trạng thái:** Todo

## T-D01-02 — `stage-runtime.ps1`: chép DLL LibRaw/libz/jpeg62, CRT app-local, ORT/DirectML theo manifest
- **Refs:** REQ-D01-04, DEC-051, DEC-134, ADR-011, ADR-013
- **Depends:** T-D01-01
- **Files:** `scripts/stage-runtime.ps1`, `crates/literaw-app/tauri.release.conf.json` (resources), `.gitignore` (`crates/literaw-app/resources/runtime/`)
- **Mô tả:** Đọc `packaging/bundle-manifest.json`; lấy DLL LibRaw từ `LIBRAW_DIR\bin` (route B), CRT từ `$env:VCToolsRedistDir`, ORT/DirectML từ thư mục NuGet đã ghim sha256; fail nếu thiếu hoặc sha256 ORT sai.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-002 (khung: chạy script với thư mục giả thiếu `jpeg62.dll` → fail)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-03 — Sinh chuỗi NSIS từ locale (`installer.*`)
- **Refs:** REQ-D01-03, AC-D01-03
- **Depends:** T-D01-01, SPEC-F05
- **Files:** `tools/installer-lang/src/*.ts`, `tools/installer-lang/test/*.test.ts`, `package.json` (script `installer:lang`), `locales/vi.json`, `locales/en.json` (nhóm `installer.*`), `crates/literaw-app/installer/lang/{vi,en}.nsh` (sinh)
- **Mô tả:** Sinh `LangString` cho `LANG_VIETNAMESE`/`LANG_ENGLISH`, escape `$`→`$$`, `"`→`$\"`, xuống dòng→`$\r$\n`; thêm bước `git diff --exit-code installer/lang` vào spec-gate.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-PKG-001
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; reviewer bản ngữ duyệt chuỗi vi.
- **Trạng thái:** Todo

## T-D01-04 — `AppPaths` (installed/portable) + dò WebView2 + MessageBox song ngữ
- **Refs:** REQ-D01-16, REQ-D01-17, AC-D01-11, AC-D01-12, `contracts/portable-layout.md`
- **Depends:** T-D01-01, SPEC-F06
- **Files:** `crates/literaw-app/src/paths.rs`, `crates/literaw-app/src/webview_check.rs`, `crates/literaw-app/src/main.rs`, `crates/literaw-app/tests/paths.rs`
- **Mô tả:** Theo plan §2.6; `webview_data` đặt qua `data_directory`; dò runtime bằng `GetAvailableCoreWebView2BrowserVersionString` (qua `webview2-com` có sẵn trong cây phụ thuộc Tauri) trước khi dựng Tauri; mã thoát 3/4.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PKG-003
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-05 — Cấu hình bundle NSIS release + offline override
- **Refs:** REQ-D01-01, REQ-D01-02, REQ-D01-07, REQ-D01-09, REQ-D01-20, `contracts/tauri.bundle.conf.json`
- **Depends:** T-D01-02
- **Files:** `crates/literaw-app/tauri.conf.json`, `crates/literaw-app/tauri.release.conf.json`, `crates/literaw-app/tauri.offline.conf.json`, `scripts/sync-version.mjs`
- **Mô tả:** `installMode: both` (mặc định per-user — DEC-126), `languages` vi/en, `displayLanguageSelector`, `compression: lzma`, `webviewInstallMode` theo biến thể; `sync-version.mjs --check` fail khi lệch.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PKG-001 (bước kiểm phiên bản)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-06 — `check-bundle.ps1` + `check-size.ps1` vào workflow
- **Refs:** REQ-D01-05, REQ-D01-19, AC-D01-04, AC-D01-14, DEC-125
- **Depends:** T-D01-05
- **Files:** `scripts/check-bundle.ps1`, `scripts/check-size.ps1`, `.github/workflows/win-nsis-smoke.yml`
- **Mô tả:** 7-Zip giải nén `$PLUGINSDIR`/payload; so manifest + sha256; `dumpbin /dependents` đệ quy; ngân sách 80/85/230/200 MB; xuất `dist/bundle-report.json`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-002, TC-PERF-PKG-001
- **DoD:** DoD chung + các test ở mục "Test trước" xanh (kèm một lần chạy cố ý thiếu `jpeg62.dll` → đỏ, đính link run).
- **Trạng thái:** Todo

## T-D01-07 — Hook NSIS: liên kết tệp không chiếm mặc định, gỡ cài hỏi dữ liệu, mã thoát
- **Refs:** REQ-D01-08, REQ-D01-10, REQ-D01-12, REQ-D01-13, REQ-D01-14, REQ-D01-21, DEC-132, DEC-133, `contracts/installer-cli.md`
- **Depends:** T-D01-03, T-D01-04
- **Files:** `crates/literaw-app/installer/hooks.nsh`
- **Mô tả:** Theo plan §2.4 và contract; `/NOASSOC`; nhớ lựa chọn khi nâng cấp; gỡ im lặng giữ dữ liệu; không xoá `license.lic`/`settings.json`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review hook vì đụng registry)
- **Test trước:** TC-E2E-PKG-005, TC-E2E-PKG-006 (script PowerShell chụp registry trước/sau)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh trên VM Win11.
- **Trạng thái:** Todo

## T-D01-08 — argv + single instance + event `app://open-files`
- **Refs:** REQ-D01-11, AC-D01-07
- **Depends:** T-D01-07, SPEC-F04
- **Files:** `crates/literaw-app/src/cli.rs`, `crates/literaw-app/src/main.rs`, `crates/literaw-app/Cargo.toml` (`tauri-plugin-single-instance`), `crates/literaw-app/tests/cli.rs`
- **Mô tả:** Chuẩn hoá đường dẫn (Unicode, ngoặc kép, tương đối → tuyệt đối theo CWD của lần gọi thứ hai), bỏ cờ nội bộ; phát event; `pendingOpen` cho cold start.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PKG-002
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; `cargo deny check` xanh.
- **Trạng thái:** Todo

## T-D01-09 — `--smoke-test` + `install-smoke.ps1`
- **Refs:** REQ-D01-06, AC-D01-05
- **Depends:** T-D01-05
- **Files:** `crates/literaw-app/src/smoke.rs`, `crates/literaw-app/src/main.rs`, `models/test/identity.onnx` (tự tạo, ghi vào `models.lock.json` với `dev_only: false`, license nội bộ), `fixtures/raw/smoke.dng` (ảnh tự chụp/tự tạo, license dự án), `scripts/install-smoke.ps1`
- **Mô tả:** Cài `/S` vào thư mục tạm, chạy smoke, kiểm JSON, gỡ `/S`; fail khi mã khác 0 hoặc quá 60 s.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-003
- **DoD:** DoD chung + các test ở mục "Test trước" xanh trên `windows-latest`.
- **Trạng thái:** Todo

## T-D01-10 — Job `build` trong `release.yml` (chưa ký) + `SHA256SUMS.txt`
- **Refs:** REQ-D01-01, REQ-D01-05, REQ-D01-06, REQ-D01-19, `contracts/ci/release-build.yml`
- **Depends:** T-D01-06, T-D01-08, T-D01-09
- **Files:** `.github/workflows/release.yml`, `scripts/write-checksums.ps1`
- **Mô tả:** Chép từ contract; toolchain từ `rust-toolchain.toml` (không `@stable` — F00 `CI_TOOLCHAIN_UNPINNED`); để chỗ trống có nhãn cho bước D02/D03; artefact `dist/`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-001 (dry-run trên tag `v0.0.0-rc.0` ở fork/nhánh thử)
- **DoD:** DoD chung + `speclint ci-lint` xanh; link run dry-run trong verification.
- **Trạng thái:** Todo

## T-D01-11 — Portable zip + `README-portable.txt`
- **Refs:** REQ-D01-15, REQ-D01-16, AC-D01-11, `contracts/portable-layout.md`
- **Depends:** T-D01-10
- **Files:** `scripts/make-portable.ps1`, `packaging/README-portable.txt` (sinh từ locale `installer.portable.readme`)
- **Mô tả:** Zip từ thư mục cài đã stage (cùng binary đã ký khi có D02), thêm `portable.flag`; ghi sha256.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-E2E-PKG-008 (script kiểm registry/AppData trước–sau)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-12 — Script E2E installer dùng chung CI/VM
- **Refs:** REQ-D01-18, REQ-D01-22, `contracts/installer-test-matrix.md`
- **Depends:** T-D01-07, T-D01-09
- **Files:** `tools/installer-e2e/*.ps1`, `tools/installer-e2e/README.md`
- **Mô tả:** Mỗi hàng ma trận = một hàm PowerShell trả JSON `{id, pass, evidence}`; tham số OS/chế độ/biến thể; chạy được không cần UI (trừ hàng đánh dấu thủ công).
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-PKG-009 (đường dẫn Unicode) chạy trên runner
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-13 — Chạy ma trận trên VM sạch (RC đầu tiên) + ký verification
- **Refs:** REQ-D01-22, AC-D01-15, AC-D01-02, AC-D01-06, AC-D01-09
- **Depends:** T-D01-10, T-D01-11, T-D01-12
- **Files:** `specs/features/SPEC-D01-nsis-installer-portable/verification.md`
- **Mô tả:** QA chạy toàn bộ ma trận trên Win10 22H2, Win11 23H2, Win11 24H2 (Hyper-V snapshot); dán JSON kết quả + ảnh chụp; mở bug cho hàng fail.
- **Routing:** model=human · agent=— (QA/Release Engineer)
- **Test trước:** —
- **DoD:** 0 hàng P0 fail; verification §1–§2 điền đủ.
- **Trạng thái:** Todo
