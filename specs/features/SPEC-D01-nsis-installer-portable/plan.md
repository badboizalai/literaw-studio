---
id: PLAN-D01
spec: SPEC-D01
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-D01

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Bản offline kèm WebView2; portable không cần mạng; installer chuẩn chỉ cần mạng khi thiếu WebView2 |
| 2.1–2.2 Không phá hủy | Đạt | Gỡ cài không bao giờ đụng ảnh/sidecar/preset người dùng; xoá cache/model/log chỉ khi người dùng chọn |
| 5.1 Không hardcode chuỗi | Đạt | Chuỗi NSIS sinh từ `locales/*.json` (`installer.*`); MessageBox WebView2 nhúng chuỗi từ locale lúc build |
| 8.2 LGPL LibRaw | Đạt | `libraw.dll` thay được, kèm license + đề nghị nguồn trong `licenses/LibRaw/` |
| 8.4 THIRD_PARTY_NOTICES | Đạt (phụ thuộc D07) | `check-bundle` fail nếu thiếu `licenses/THIRD_PARTY_NOTICES.txt` |
| 10 Test-first | Đạt | Manifest + smoke test viết trước khi đổi cấu hình bundle; resolver đường dẫn portable có unit test |
| 12.1 Không panic | Đạt | Thiếu WebView2 → MessageBox + mã 3; smoke test bắt thoát im lặng |
| 12.3 Ký số | Chuyển D02 | D01 sinh artefact chưa ký; `signCommand` để trống tới D02 |

## 2. Thiết kế
### 2.1 Tệp và vị trí
```
crates/literaw-app/
  tauri.conf.json                # bundle chung (dev/smoke)
  tauri.release.conf.json        # override release: resources đầy đủ, createUpdaterArtifacts (D03)
  tauri.offline.conf.json        # override: webviewInstallMode offlineInstaller, tên tệp -offline-setup
  installer/hooks.nsh            # contracts/installer-hooks.nsh
  installer/lang/{vi,en}.nsh     # SINH TỰ ĐỘNG từ locales (không sửa tay)
  src/paths.rs                   # AppPaths: installed vs portable (REQ-D01-16)
  src/cli.rs                     # argv: đường dẫn tệp, --smoke-test, --crash-monitor (F06)
  src/smoke.rs                   # --smoke-test: LibRaw decode + ORT CPU session → JSON
  src/webview_check.rs           # dò WebView2 trước khi dựng Tauri; MessageBox Win32
tools/installer-lang/            # TS: locales → installer/lang/*.nsh (pnpm installer:lang)
scripts/
  stage-runtime.ps1              # chép DLL (LibRaw, libz, jpeg62, CRT, ORT, DirectML) vào resources
  check-bundle.ps1               # giải nén 7z, so manifest + sha256, dumpbin /dependents
  check-size.ps1                 # ngân sách DEC-125
  make-portable.ps1              # zip portable + SHA256SUMS.txt
  install-smoke.ps1              # /S cài, --smoke-test, gỡ /S
```

### 2.2 Luồng build trong `release.yml` (job `build`)
```mermaid
flowchart LR
  A["checkout + toolchain (rust-toolchain.toml)"] --> B["LibRaw route B (ADR-011)\nlibraw.dll + libz.dll + jpeg62.dll"]
  B --> C["ORT 1.24.4 DML + DirectML 1.15.4 (ADR-013)"]
  C --> D["stage-runtime.ps1\n+ CRT app-local từ VCToolsRedistDir"]
  D --> E["tauri build --config tauri.release.conf.json\n(NSIS, chưa ký)"]
  E --> F["check-bundle.ps1 (manifest, sha256, dumpbin)"]
  F --> G["install-smoke.ps1 (/S → --smoke-test → gỡ /S)"]
  G --> H["make-portable.ps1 + check-size.ps1"]
  H --> I["[D02] ký Authenticode + verify"]
  I --> J["[D03] .sig minisign + latest.json"]
  J --> K["upload artefact dist/"]
  E -.offline.-> E2["tauri build --config tauri.offline.conf.json"]
```
- Thứ tự quan trọng: D02 ký các binary **bên trong** qua `signCommand` khi Tauri đóng gói (DEC-131), rồi ký `*-setup.exe`; portable zip đóng gói **sau** khi exe/DLL nội bộ đã ký để hai biến thể chứa cùng binary.
- `stage-runtime.ps1` đọc `contracts/bundle-manifest.json` làm nguồn duy nhất (không lặp danh sách tệp trong YAML).

### 2.3 Bộ tệp runtime và nạp DLL
| Nhóm | Vị trí trong `$INSTDIR` | Cách nạp | Nguồn |
|---|---|---|---|
| `libraw.dll`, `libz.dll`, `jpeg62.dll` | gốc (cạnh exe) | import tĩnh (liên kết lúc nạp) | ADR-011, DEC-051 |
| `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` | gốc | import tĩnh; app-local (DEC-134) | `%VCToolsRedistDir%\x64\Microsoft.VC*.CRT` |
| `onnxruntime.dll`, `DirectML.dll` (+ `onnxruntime_providers_shared.dll` nếu gói có) | `ort/` | `load-dynamic` + sha256 ghim (ADR-013) | NuGet |
| `lensfun/`, `presets/`, `models.lock.json` | thư mục con | đọc dữ liệu | DEC-057, L04, M02 |
| `licenses/` | thư mục con | — | D07 |
`check-bundle` dùng danh sách "DLL hệ thống được phép" (KnownDLLs + API set `api-ms-win-*` + `d3d12.dll`, `dxgi.dll`, `WebView2Loader` tĩnh) trong manifest; mọi phụ thuộc khác phải có trong manifest.

### 2.4 Liên kết tệp (DEC-133)
- Không dùng `bundle.fileAssociations` của Tauri (ghi giá trị mặc định `.ext`). Hook `NSIS_HOOK_POSTINSTALL`:
  1. Đọc `Software\LiteRAW\Installer\FileAssoc` (nâng cấp) → nếu chưa có: `/NOASSOC` ⇒ 0; im lặng ⇒ 1; tương tác ⇒ MessageBox `installer.assoc.prompt` (mặc định Có).
  2. Nếu 1: `SHCTX\Software\Classes\LiteRAW.Raw` (FriendlyTypeName, DefaultIcon, `shell\open\command` = `"$INSTDIR\literaw-studio.exe" "%1"`); với mỗi đuôi: `SHCTX\Software\Classes\.<ext>\OpenWithProgids\LiteRAW.Raw` (REG_NONE rỗng) + `SystemFileAssociations\.<ext>\shell\LiteRAW` (menu chuột phải); gọi `SHChangeNotify(SHCNE_ASSOCCHANGED)`.
  3. Không ghi `(Default)` của `.<ext>`, không chạm `HKCU\...\FileExts\.<ext>\UserChoice`.
- Gỡ: xoá đúng các khoá trên (giữ khoá `.<ext>` của app khác).

### 2.5 Đơn phiên bản + mở tệp
- `tauri-plugin-single-instance`: phiên bản thứ hai gửi `argv` → phiên bản đầu phát `app://open-files {paths}` (đã chuẩn hoá, bỏ cờ) và đưa cửa sổ lên trước; cold start: `cli.rs` đưa `paths` vào `app_get_state().pendingOpen`, U01 tiêu thụ.
- `--smoke-test <file>`: không dựng cửa sổ; nạp LibRaw (decode đầy đủ 1 tệp), tạo `ort::Session` CPU với model nhỏ nhúng test (`models/test/identity.onnx`, 1 KB, tự tạo — không model bên thứ ba), in JSON `{version, libraw:{ok,dims}, ort:{cpu:{ok}}, elapsed_ms}`; mã thoát 0/10/11.
- `--crash-monitor` (F06) và `--smoke-test` được xử lý trước khi khởi tạo Tauri.

### 2.6 Portable (`AppPaths`)
```rust
pub enum InstallKind { Installed { per_machine: bool }, Portable { root: PathBuf } }
pub struct AppPaths { pub config: PathBuf, pub data_local: PathBuf, pub cache: PathBuf, pub logs: PathBuf,
                      pub crash: PathBuf, pub models: PathBuf, pub license: PathBuf, pub webview_data: PathBuf }
impl AppPaths { pub fn resolve(exe_dir: &Path, env: &dyn EnvLookup) -> Result<Self, PathsError>; }
```
- Portable khi tồn tại `exe_dir/portable.flag`; `.\data\` không ghi được (ổ chỉ đọc) → MessageBox song ngữ + thoát mã 4 (không rơi về `%APPDATA%` ngầm).
- `webview_data` → `WebviewWindowBuilder::data_directory` (cả hai chế độ; installed = `%LOCALAPPDATA%\LiteRAW\webview` để gỡ sạch được — DEC-132).
- F06 (`logs`, `crash`), U09 (settings), M02 (models), D04 (license) **phải** lấy đường dẫn từ `AppPaths` — không tự ghép `%APPDATA%`.

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| NSIS qua Tauri trên `windows-latest` (chọn — ADR-009) | Ký được, MSVC thật, cùng chuỗi với updater |
| MSI/WiX | Không 1.0 (ADR-009) |
| `bundle.fileAssociations` của Tauri | Loại — có thể chiếm mặc định (DEC-133) |
| Component page NSIS tuỳ biến (checkbox liên kết) | Cần template NSIS riêng → khó nâng cấp Tauri; dùng MessageBox 1 lần + nhớ lựa chọn |
| Cài VC++ Redistributable (vc_redist.x64.exe) | Cần admin → trái NFR-028; chọn CRT app-local (DEC-134) |
| CRT tĩnh `+crt-static` | LibRaw DLL vẫn cần CRT động (route B, `/MD`); trộn CRT tĩnh/động rủi ro heap → loại |
| Portable chung thư mục dữ liệu với bản cài | Loại — phá tính di động, ghi registry WebView2 |

## 3. Contracts
- `contracts/tauri.bundle.conf.json`, `contracts/installer-hooks.nsh`, `contracts/bundle-manifest.json` (+ `.schema.json`), `contracts/installer-cli.md`, `contracts/portable-layout.md`, `contracts/installer-test-matrix.md`, `contracts/ci/release-build.yml`.
- i18n: nhóm `installer.*` (spec §6). IPC: event `app://open-files`, trường `portable`, `pendingOpen` trong `app_get_state` (đăng ký theo SPEC-F04).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Sinh `installer/lang/*.nsh` từ locale (escape `$`, `"`, xuống dòng; đủ key) | TC-UNIT-PKG-001 |
| Unit | Phân tích argv (đường dẫn Unicode, dấu ngoặc, cờ lẫn tệp), chuyển tiếp single-instance | TC-UNIT-PKG-002 |
| Unit | `AppPaths::resolve` installed/portable/ổ chỉ đọc | TC-UNIT-PKG-003 |
| Integration (CI Windows) | Đồng bộ phiên bản + build; `check-bundle`; smoke test cài im lặng | TC-INT-PKG-001, TC-INT-PKG-002, TC-INT-PKG-003 |
| E2E (VM + CI) | Ma trận `contracts/installer-test-matrix.md` | TC-E2E-PKG-001 … TC-E2E-PKG-010 |
| Perf | Kích thước artefact, dung lượng sau cài | TC-PERF-PKG-001 |
VM: Hyper-V snapshot sạch (ENV-VM-CLEAN, `01_TEST_STRATEGY`) Win10 22H2, Win11 23H2, Win11 24H2; script `tools/installer-e2e/*.ps1` chạy được cả trên runner và VM; kết quả xuất JSON để dán vào `verification.md`.

## 5. Rollout
- S8: bundle + manifest + smoke trong `win-nsis-smoke.yml` (nightly) — chưa ký. S9 (Beta): `release.yml` đầy đủ sau khi D02 có cert; nếu chưa có cert (BLK-004) Beta phát bản chưa ký kèm SHA256 + hướng dẫn SmartScreen.
- Không có migration dữ liệu. `AppPaths` phải vào trước khi F06/U09/M02/D04 hoàn tất để tránh hai chuẩn đường dẫn (DEC-132).
- Bản offline chỉ build trên tag (không nightly) để tiết kiệm thời gian CI.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Hook NSIS Tauri 2.x khác tài liệu (macro, `SHCTX`, ngôn ngữ) | TB | Spike 0,5 ngày ở T-D01-01 trên bản Tauri đã ghim; giữ hook nhỏ |
| Runner Windows Server ≠ Win10/11 client | TB | Hàng WebView2 vắng/Standard User chỉ trên VM; CI chỉ chạy hàng phù hợp |
| CRT app-local lệch bản giữa exe và LibRaw | Thấp | Cùng toolset MSVC trong một job; smoke test + `dumpbin` |
| Dung lượng vượt 80 MB do ORT/DirectML (~40 MB) | TB | Nén lzma, loại `onnxruntime_providers_shared` nếu không cần; báo xu hướng mỗi tag |
| SmartScreen/AV chặn bản chưa ký (RISK-010) | Cao ở Beta sớm | D02; hướng dẫn sổ tay; nộp mẫu cho AV |
