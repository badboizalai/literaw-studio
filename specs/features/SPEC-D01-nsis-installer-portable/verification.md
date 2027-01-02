---
id: VER-D01
spec: SPEC-D01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D01

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D01-01 | REQ-D01-01, REQ-D01-20 | TC-INT-PKG-001 | Một phần | T-D01-05: `node --test scripts/sync-version.mjs` trên Windows x64 với `LITERAW_NSIS_SMOKE=1` (3/3 đạt): build bản chuẩn (27,76 MiB) và offline (313,00 MiB), version resource của exe khớp. Runtime stage thật nhưng notices là tệp giả. Còn chờ cài thử trên máy sạch (T-D01-09/T-D01-13). |
| AC-D01-02 | REQ-D01-02, REQ-D01-14 | TC-E2E-PKG-001, TC-E2E-PKG-004 | Một phần | T-D01-01 spike Windows (MakeNSIS 3.13, tài khoản không nâng quyền): `asInvoker`, `/S /ALLUSERS` mã 4, `/S` cài `%LOCALAPPDATA%\Programs\LiteRAW Studio` (HKCU), hạ cấp `/S`/`/P` mã 2; còn chờ VM Standard User (UAC per-machine tương tác) & nâng cấp N-1→N (T-D01-07/T-D01-13). T-D01-07: kiểm tra tĩnh đường nâng cấp tại chỗ và chặn hạ cấp trước khi ghi đích. |
| AC-D01-03 | REQ-D01-03 | TC-UNIT-PKG-001, TC-E2E-PKG-002 | Một phần | TC-UNIT-PKG-001 Pass (3/3): escape NSIS, phát hiện tên trùng và đủ 11 khóa mỗi ngôn ngữ. `pnpm installer:lang --check` khớp đầu ra và từ chối tệp lệch. Xóa khóa tiếng Anh cho lỗi `KEY_PARITY`. Biên dịch mẫu tối thiểu với MakeNSIS 3.10 thành công. TC-E2E-PKG-002 chờ tích hợp bộ cài và chạy Windows. |
| AC-D01-04 | REQ-D01-04, REQ-D01-05 | TC-INT-PKG-002 | Một phần | T-D01-02 + T-D01-06: `cargo test -p literaw-app --test bundle_manifest` (4/4 Pass), `cargo test -p notices` (14/14 Pass); Windows x64 `scripts/check-bundle.ps1` trên `LiteRAW Studio_0.1.0_x64-setup.exe` chuẩn (7-Zip giải nén 278 tệp, khớp SHA-256 + pin ORT/DirectML, `dumpbin /dependents` đệ quy Pass, `dist/bundle-report.json` `ok=true`); bản cố ý thiếu `jpeg62.dll` fail đúng 2 lỗi (`missing jpeg62.dll`, `unresolved dependency libraw.dll -> jpeg62.dll`). Canary CI `win-nsis-smoke.yml`: chuẩn ([53319345055](https://github.com/badboizalai/literaw-studio/actions/runs/53319345055)), thiếu `jpeg62.dll` ([53319349359](https://github.com/badboizalai/literaw-studio/actions/runs/53319349359)). Bản offline/portable chờ T-D01-10/T-D01-11. |
| AC-D01-05 | REQ-D01-06 | TC-INT-PKG-003 | Một phần | Trên WSL, CLI giải mã DNG 64×48 qua LibRaw và chạy Identity qua ORT CPU 1.24.4 trong 42 ms, mã 0. CLI trả mã 10 khi thiếu RAW và mã 11 khi thiếu ORT. PowerShell 7 trên Linux kiểm cú pháp, thu stdout, xác thực JSON, mã thoát và timeout. `cargo test -p literaw-app --lib smoke:: -- --include-ignored` trên Windows x64 với ORT 1.24.4: 3/3 đạt. Còn chờ Windows: cài/gỡ NSIS im lặng và chạy lại khi bỏ `libz.dll`. |
| AC-D01-06 | REQ-D01-07, REQ-D01-08, REQ-D01-09 | TC-E2E-PKG-003 | Chưa chạy VM | T-D01-07: MakeNSIS 3.10 `-WX` biên dịch fixture x64 chuẩn và offline với include/plugin Tauri ghim. Kiểm tra tĩnh xác nhận WebView2 xử lý trước khi ghi đích. Chờ máy sạch có mạng và không mạng. |
| AC-D01-07 | REQ-D01-10, REQ-D01-11 | TC-E2E-PKG-005, TC-UNIT-PKG-002 | Chưa chạy VM | T-D01-07: kiểm tra tĩnh danh sách chín đuôi RAW/DNG và khoá riêng trong SHCTX. Chờ chụp registry và thử luồng Explorer trên VM. |
| AC-D01-08 | REQ-D01-10 | TC-E2E-PKG-005 | Chưa chạy VM | T-D01-07: kiểm tra tĩnh nhánh `/NOASSOC`, REG_NONE và thao tác xoá registry có giới hạn. Chờ kiểm thử lựa chọn đã lưu và snapshot registry trên VM. |
| AC-D01-09 | REQ-D01-12 | TC-E2E-PKG-006 | Chưa chạy VM | T-D01-07: kiểm tra tĩnh nhánh xác nhận mặc định Không, giới hạn payload, vùng dữ liệu và chặn reparse point. Chờ fixture junction, tệp ngoài payload và gỡ `/S` trên VM. |
| AC-D01-10 | REQ-D01-13, REQ-D01-21 | TC-E2E-PKG-007 | Chưa chạy VM | T-D01-07: kiểm tra tĩnh bước chặn tiến trình và kiểm tra ghi. Chờ thử app đang chạy, thư mục đích Unicode và các mã thoát trên VM. [Stub NSIS 3.13](https://github.com/NSIS-Dev/nsis/blob/v313/Source/exehead/Main.c#L404-L409) trả kết quả khởi chạy bản sao khi gọi thẳng `uninstall.exe`. Cần kiểm riêng mã thoát của tiến trình gỡ bằng bản sao tạm với `_?=` và đối chiếu với hợp đồng CLI. |
| AC-D01-11 | REQ-D01-15, REQ-D01-16 | TC-E2E-PKG-008, TC-UNIT-PKG-003 | Một phần | T-D01-04: TC-UNIT-PKG-003 Pass (`cargo test -p literaw-app --test paths`: WSL 7/7, Windows 4/4); còn chờ TC-E2E-PKG-008 trên VM (T-D01-11) |
| AC-D01-12 | REQ-D01-17 | TC-E2E-PKG-003 | Một phần | T-D01-04: TC-UNIT-PKG-003 kiểm thiếu WebView2 thoát mã 3 trước khi tạo dữ liệu; MessageBox trên VM chưa chạy |
| AC-D01-13 | REQ-D01-18 | TC-E2E-PKG-009 | Chưa chạy | |
| AC-D01-14 | REQ-D01-19 | TC-PERF-PKG-001 | Một phần | T-D01-06: Windows x64 `scripts/check-size.ps1 -Dist dist` trên bản chuẩn đạt (`28.50 MB` / max `80 MB`, sau cài `101.71 MB` / max `200 MB`); kiểm âm tính `-MaxSetupMB 20` và `-MaxInstalledMB 50` fail đúng ngưỡng. Bản offline/portable và xu hướng giữa các tag chờ T-D01-10/T-D01-11. |
| AC-D01-15 | REQ-D01-22 | TC-E2E-PKG-010 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PKG-001…003, TC-INT-PKG-001…003, TC-E2E-PKG-001…010, TC-PERF-PKG-001 (mô tả từng hàng E2E trong `contracts/installer-test-matrix.md`).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Installer chuẩn | ≤ 70 MB (gate 80 MB) | 28,50 MB | Windows x64 | Đạt |
| Portable zip | ≤ 85 MB | | CI | |
| Bản offline | ≤ 230 MB | | CI | |
| Dung lượng sau cài | ≤ 200 MB | 101,71 MB | Windows x64 | Đạt |
| Thời gian cài per-user | ≤ 30 s | | VM Win11 | |
| Smoke test sau cài | ≤ 60 s, mã 0 | | CI | |
| Mở RAW từ Explorer | ≤ 2 s (Tier B) | | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng. Bằng chứng cần thu: trang chọn ngôn ngữ, hộp thoại liên kết tệp, hộp thoại gỡ (vi/en), MessageBox thiếu WebView2.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key `common.installer.*` và `crates/literaw-app/installer/lang/*.nsh` khớp nguồn
- [ ] Guide `01-bat-dau#cai-dat`, `01-bat-dau#ban-portable`, `12-cau-hoi-thuong-gap#webview2`
- [ ] Narrator đọc được trang NSIS

## 5. Hiến chương
- [ ] Điều 1.1, 2.1–2.2, 5.1, 8.2, 8.4, 10, 12.1 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-D01-01…07 đã chốt theo CHG-0100. Mọi ca chạy Windows ở trên còn chờ triển khai.
- T-D01-01 (spike template NSIS trên `@tauri-apps/cli@2.13.1`, MakeNSIS v3.13):
  - **Nguồn template:** `tauri-apps/tauri`, tag `tauri-cli-v2.13.1` (`e8a798648533627cda58889c09ec970a47e56dc8`), `crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi` (Apache-2.0 OR MIT); các điểm sửa đánh dấu `LITERAW` trong `crates/literaw-app/installer/installer.nsi`.
  - **Kết quả xác minh trên Windows (không nâng quyền, `ELEVATED=False`):**
    - Hook: `!include "{{installer_hooks}}"` hoạt động với 4 macro khung (`NSIS_HOOK_PREINSTALL`, `NSIS_HOOK_POSTINSTALL`, `NSIS_HOOK_PREUNINSTALL`, `NSIS_HOOK_POSTUNINSTALL`) và `NSIS_HOOK_PREFINISHPAGE`.
    - Nâng quyền & `SHCTX`: đặt `RequestExecutionLevel user` sau `!include MultiUser.nsh` cho manifest `requestedExecutionLevel="asInvoker"` (không UAC khi mở). Bỏ `MULTIUSER_INSTALLMODE_COMMANDLINE` vì `MULTIUSER_INIT` bật MessageBox chặn khi chạy `/S /ALLUSERS` không nâng quyền; `SelectInstallScope` xử lý `/ALLUSERS`/`/CURRENTUSER` và trả mã 4 (`pf=False`, `hklm=False`). Chặn `MUI_LANGDLL_DISPLAY` khi `/P` hoặc `/UPDATE`.
    - Cài & nâng/hạ cấp: `/S /NS` cài vào `%LOCALAPPDATA%\Programs\LiteRAW Studio` (`HKCU` `CurrentUser=1`, `HKLM=False`, mã 0); hạ cấp `/S /NS` và `/P /NS` trả mã 2 và giữ nguyên bản đang có; cài đè cùng phiên bản trả mã 0.
    - Thứ tự WebView2: `!include "webview2.nsh"` nằm trước `Section Install` (trước `SetOutPath $INSTDIR`); `.onInstFailed` đặt sau `webview2.nsh` (nơi khai báo `$Webview2Version`) và gán mã thoát 3 khi `$Webview2Version == ""`.
    - Gỡ an toàn: bỏ trang checkbox và nhánh xoá đệ quy AppData của upstream; chạy `uninstall.exe /S /DELETEAPPDATA` trả mã 0, gỡ binary + khoá `HKCU` Uninstall/product, giữ nguyên sentinel trong `%LOCALAPPDATA%\app.literaw.studio` và tệp người dùng thêm trong `$INSTDIR`.
  - **Còn chờ T-D01-07/T-D01-13 trên VM sạch Win10/11 Standard User:** xác minh tương tác UAC khi chọn per-machine (`ElevateIfPerMachine`), máy thiếu WebView2 offline (mã 3) và hook dọn dữ liệu theo danh sách cho phép.
- T-D01-08: shell hiện chuyển tab sau `lib_open_path`; cần nối `imageId` vào luồng Develop đã merge và kiểm ảnh thật trên bản cài.
- T-D01-02: đã ghim SHA-256 `ort/onnxruntime.dll` (`e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40`) và `ort/DirectML.dll` (`9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1`) từ NuGet 1.24.4 / 1.15.4, bổ sung `msvcp140_1.dll` (phụ thuộc trực tiếp của `onnxruntime.dll` phát hiện khi kiểm import PE/`dumpbin`) vào `packaging/bundle-manifest.json`, `crates/literaw-app/tauri.release.conf.json` và `third_party/THIRD_PARTY.toml`, đồng thời kiểm `scripts/stage-runtime.ps1` trên Windows thật (CRT app-local + NuGet + `dumpbin /dependents` + 3 fixture âm tính TC-INT-PKG-002). Còn chờ T-D01-06/T-D01-09 đối chiếu `check-bundle` trên payload NSIS/zip thật và smoke cài trên máy sạch.
- Trước phân phối: xác nhận publisher/domain (BLK-003), chữ ký (BLK-004, SPEC-D02) và văn bản/quyền tái phân phối theo cổng Legal (SPEC-D07).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
