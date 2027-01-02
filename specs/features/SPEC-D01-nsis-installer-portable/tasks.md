---
id: TASKS-D01
spec: SPEC-D01
status: Active
---
# Tasks — SPEC-D01

1 task = 1 PR. **DoD chung:** test xanh; fmt + clippy `-D warnings`; không `unwrap` ngoài test; chuỗi người dùng qua key i18n (vi + en cùng PR); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep. CI chạy trên runner Windows của hợp đồng; các hàng Standard User/WebView2 thiếu có bằng chứng từ VM client.

Đồ thị thực thi lấy từ các dòng Depends dưới đây. IMP liên quan: IMP-FND-003, IMP-PKG-001, IMP-PKG-002, IMP-PKG-005, IMP-PKG-006.

## T-D01-01 — Spike hook NSIS trên Tauri 2.x đã ghim + manifest tệp
- **Refs:** REQ-D01-04, REQ-D01-10, `contracts/bundle-manifest.json`, `contracts/installer-hooks.nsh`
- **Depends:** T-F00-06, T-F01-03
- **Files:** `crates/literaw-app/installer/{installer.nsi,hooks.nsh}` (khung), `packaging/bundle-manifest{,.schema}.json`, `specs/features/SPEC-D01-nsis-installer-portable/verification.md` (§6)
- **Mô tả:** Xác minh hook, `SHCTX`, nhánh nâng quyền, thứ tự WebView2 và chặn xoá AppData trên template Tauri CLI ghim. Dựng khung template với per-user không nâng quyền, chỉ UAC khi chọn per-machine. Nhập manifest và kiểm schema.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-002 (validate manifest), TC-E2E-PKG-001 (cài Standard User với cả hai chế độ)
- **DoD:** DoD chung + ghi nguồn template và kết quả spike trong verification.
- **Trạng thái:** Done (PR #711)

## T-D01-02 — `stage-runtime.ps1`: chép DLL LibRaw/libz/jpeg62, CRT app-local, ORT/DirectML theo manifest
- **Refs:** REQ-D01-04, DEC-051, DEC-134, ADR-011, ADR-013
- **Depends:** T-D01-01, T-M02-06, T-D07-05
- **Files:** `scripts/stage-runtime.ps1`, `packaging/bundle-manifest{,.schema}.json` (pin runtime), `crates/literaw-app/tauri.release.conf.json` (resources), `.gitignore` (stage runtime)
- **Mô tả:** Stage route B từ CMake ghim với zlib/JPEG theo ADR-011, thêm DLL codec DEC-051/CHG-0025, CRT app-local và ORT/DirectML ghim. Cấp preset, lensfun, sample, model lock và notices theo manifest. Xác minh nguồn/pin vendor, kiểm phụ thuộc thực tế, từ chối khi thiếu tệp hoặc pin thiếu/sai.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-002 (fixture thiếu `jpeg62.dll` và pin của ORT thiếu/sai → fail)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #740)

## T-D01-03 — Sinh chuỗi NSIS từ locale (`common.installer.*`)
- **Refs:** REQ-D01-03, AC-D01-03
- **Depends:** T-D01-01, T-F05-02, T-F05-14
- **Files:** `tools/installer-lang/src/*.ts`, `tools/installer-lang/test/*.test.ts`, `package.json` (script `installer:lang`), `locales/{vi,en}.json` (`common.installer.*`), `crates/literaw-app/installer/lang/{vi,en}.nsh` (sinh), `.github/workflows/spec-gate.yml`, `ui/src/lib/i18n/keys.gen.ts` (sinh)
- **Mô tả:** Sinh LangString từ nhóm `common.installer` cho Vietnamese/English, escape đô-la, ngoặc kép và xuống dòng; kiểm drift LangString cùng các bước kiểm/generate i18n hiện có.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-PKG-001
- **DoD:** DoD chung + các test ở mục "Test trước" xanh; reviewer bản ngữ duyệt chuỗi vi.
- **Trạng thái:** Done (PR #725)

## T-D01-04 — `AppPaths` (installed/portable) + dò WebView2 + MessageBox song ngữ
- **Refs:** REQ-D01-16, REQ-D01-17, AC-D01-11, AC-D01-12, `contracts/portable-layout.md`
- **Depends:** T-D01-01, T-D01-03, T-F06-06, T-U09-09, T-U09-16, T-U08-13, T-U07-01, T-M02-04
- **Files:** `crates/literaw-app/src/{paths.rs,webview_check.rs,main.rs,lib.rs}`, `crates/literaw-app/src/commands/{diagnostics,onboarding}.rs`, `crates/literaw-app/src/ipc/{storage,commands,ai}.rs`, `crates/literaw-app/src/preset/plan.rs`, `crates/literaw-telemetry/src/{init,crash}.rs`, `crates/literaw-app/{Cargo.toml,tauri.conf.json,tests/paths.rs}`
- **Mô tả:** Theo plan §2.6 và contract portable. Đưa đường dẫn vào các điểm gọi thật, kể cả trước Tauri; dùng WebView2 loader và Windows crates hiện có. Kiểm bằng resolver và khởi động từ thư mục giải nén/ổ chỉ đọc; giữ đường dẫn mặc định bản cài và quy tắc P13.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PKG-003 (resolver và khởi động bằng thư mục chạy thử chưa đóng gói)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #753)

## T-D01-05 — Cấu hình bundle NSIS release + offline override
- **Refs:** REQ-D01-01, REQ-D01-02, REQ-D01-07, REQ-D01-09, REQ-D01-20, `contracts/tauri.bundle.conf.json`
- **Depends:** T-D01-02, T-D01-03, T-D01-04
- **Files:** `crates/literaw-app/tauri.conf.json`, `crates/literaw-app/tauri.release.conf.json`, `crates/literaw-app/tauri.offline.conf.json`, `crates/literaw-app/build.rs` (version resource), `scripts/sync-version.mjs`
- **Mô tả:** Áp cấu hình bundle theo contract, `mainBinaryName: literaw-studio`, giữ identifier đã merge. Dùng template ghim với `both` và override offline chồng lên release. `sync-version.mjs --check` so SemVer workspace/app/tag, kiểm version resource của exe.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PKG-001 (version drift, config merge, smoke compile hai biến thể)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #773)

## T-D01-06 — `check-bundle.ps1` + `check-size.ps1` vào workflow
- **Refs:** REQ-D01-05, REQ-D01-19, AC-D01-04, AC-D01-14, DEC-125
- **Depends:** T-D01-05, T-D01-07, T-D01-09
- **Files:** `scripts/check-bundle.ps1`, `scripts/check-size.ps1`, `.github/workflows/win-nsis-smoke.yml`
- **Mô tả:** Canary bundle bản chuẩn và chạy smoke. 7-Zip giải nén đúng payload, kiểm danh sách và sha256, `dumpbin /dependents` đệ quy. Kiểm ngân sách theo DEC-125 cho các biến thể đang build; xuất `dist/bundle-report.json`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-002, TC-PERF-PKG-001
- **DoD:** DoD chung + các test ở mục "Test trước" xanh (kèm một lần chạy cố ý thiếu `jpeg62.dll` → đỏ, đính link run).
- **Trạng thái:** Done (PR #822)

## T-D01-07 — Hook NSIS: liên kết tệp không chiếm mặc định, gỡ an toàn, mã thoát
- **Refs:** REQ-D01-08, REQ-D01-10, REQ-D01-12, REQ-D01-13, REQ-D01-14, REQ-D01-21, DEC-132, DEC-133, `contracts/installer-cli.md`
- **Depends:** T-D01-05
- **Files:** `crates/literaw-app/installer/{installer.nsi,hooks.nsh}`
- **Mô tả:** Hiện thực plan §2.4 và CLI contract: so phiên bản, chặn tệp khoá, WebView2 chạy trước ghi đích; `/NOASSOC` gỡ đúng liên kết cũ. Giới hạn gỡ cài vào tệp đã kê và dữ liệu máy xác minh được, bỏ generic delete AppData của Tauri.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review hook vì đụng registry)
- **Test trước:** TC-E2E-PKG-003, TC-E2E-PKG-004, TC-E2E-PKG-005 (registry), TC-E2E-PKG-006, TC-E2E-PKG-007 (fixture tệp ngoài payload, junction và gỡ im lặng)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh trên VM Win11.
- **Trạng thái:** In Progress (PR #783) — chờ ma trận kiểm thử trên VM Windows.

## T-D01-08 — Kiểm mở RAW từ Explorer qua shell hiện có
- **Refs:** REQ-D01-11, AC-D01-07
- **Depends:** T-D01-06, T-U01-12, T-U02-04, T-P11-20, T-U04-13
- **Files:** `crates/literaw-app/tests/open_paths.rs`, `tools/installer-e2e/open-paths.ps1`, `ui/src/lib/shell/{openPaths.ts,AppShell.svelte}`, `ui/tests/shell/openPaths.test.ts`
- **Mô tả:** Xác minh bản cài mở ảnh thật qua argv/cold start/single-instance; dùng đường dẫn Unicode tương đối và kiểm theo CWD của caller, kiểm `app://open-paths` và chỉ một cửa sổ. Nối `imageId` từ `lib_open_path` vào cùng điểm mở ảnh mà U04 dùng cho Library. Giữ IPC và pipeline hiện có.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PKG-002 (tái dùng kiểm thử U01), TC-E2E-PKG-005 (Explorer cold/warm)
- **DoD:** DoD chung + ảnh thật có preview qua luồng shell trên VM Windows theo AC-D01-07.
- **Trạng thái:** Todo

## T-D01-09 — `--smoke-test` + `install-smoke.ps1`
- **Refs:** REQ-D01-06, AC-D01-05
- **Depends:** T-D01-07, T-P01-20, T-M02-06
- **Files:** `crates/literaw-app/src/{smoke.rs,main.rs,lib.rs}`, `crates/literaw-app/tests/fixtures/identity.onnx` (tự tạo, nhúng cho smoke), `fixtures/raw/smoke.dng` (fixture dự án được phép dùng), `scripts/install-smoke.ps1`
- **Mô tả:** Cài `/S` vào thư mục tạm, chạy smoke trước bootstrap Tauri với decoder P01 và ORT CPU ghim, bắt stdout, gỡ `/S`; fail khi không có JSON hợp lệ, mã khác 0 hoặc quá ngưỡng. Fixture smoke không là model sản phẩm, không sửa model lock.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-003
- **DoD:** DoD chung + các test ở mục "Test trước" xanh trên `windows-latest`.
- **Trạng thái:** Done (PR #802) — chưa chạy `install-smoke.ps1` với bộ cài thật trên Windows.

## T-D01-10 — Job `build` trong `release.yml` (chưa ký) + `SHA256SUMS.txt`
- **Refs:** REQ-D01-01, REQ-D01-05, REQ-D01-06, REQ-D01-19, `contracts/ci/release-build.yml`
- **Depends:** T-D01-06, T-D01-11, T-M02-15
- **Files:** `.github/workflows/release.yml`, `scripts/write-checksums.ps1`
- **Mô tả:** Thêm job `build` theo contract CI, giữ job `models` hiện có. Tag build hai setup vào `dist/`, kiểm và zip portable, sau đó ghi checksum. Artefact chưa ký chỉ dùng nội bộ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PKG-001 (dry-run trên tag `v0.0.0-rc.0` ở fork/nhánh thử)
- **DoD:** DoD chung + `speclint ci-lint` xanh; link run dry-run trong verification.
- **Trạng thái:** Todo

## T-D01-11 — Portable zip + `README-portable.txt`
- **Refs:** REQ-D01-15, REQ-D01-16, AC-D01-11, `contracts/portable-layout.md`
- **Depends:** T-D01-04, T-D01-06
- **Files:** `scripts/make-portable.ps1`, `packaging/README-portable.txt` (sinh từ locale `common.installer.portable.readme`)
- **Mô tả:** Zip cùng payload đã kiểm của bản chuẩn, không dùng tệp người dùng hay runtime đã cài trên runner; thêm `portable.flag` và README, đối chiếu lại manifest/hash. Job release ghi checksum.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-E2E-PKG-008 (script kiểm registry/AppData trước–sau)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-12 — Script E2E installer dùng chung CI/VM
- **Refs:** REQ-D01-18, REQ-D01-22, `contracts/installer-test-matrix.md`
- **Depends:** T-D01-08, T-D01-11
- **Files:** `tools/installer-e2e/*.ps1`, `tools/installer-e2e/README.md`
- **Mô tả:** Chạy các hàng tự động theo ma trận, tái dùng smoke và ca Open with có sẵn; xuất JSON `{id, pass, evidence}` cho từng hàng. Ghi rõ hàng thủ công yêu cầu kiểm trên VM client.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-PKG-009 (đường dẫn Unicode và tài khoản có dấu trên VM)
- **DoD:** DoD chung + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-D01-13 — Chạy ma trận trên VM sạch (RC đầu tiên) + ký verification
- **Refs:** REQ-D01-22, AC-D01-15, AC-D01-02, AC-D01-06, AC-D01-09
- **Depends:** T-D01-10, T-D01-12
- **Files:** `specs/features/SPEC-D01-nsis-installer-portable/verification.md`
- **Mô tả:** QA chạy toàn bộ ma trận trên Win10 22H2, Win11 23H2, Win11 24H2 (Hyper-V snapshot); dán JSON kết quả + ảnh chụp; mở bug cho hàng fail.
- **Routing:** model=human · effort=high · QA/Release Engineer
- **Test trước:** TC-E2E-PKG-010 (trước RC, xác nhận ma trận nhận diện hàng P0 fail và chặn phát hành)
- **DoD:** Đủ kết quả từng hàng và bằng chứng cho RC nội bộ; đường phát hành công khai chờ ký D02 và cổng Legal D07.
- **Trạng thái:** Todo
