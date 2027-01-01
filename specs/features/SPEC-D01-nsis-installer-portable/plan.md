---
id: PLAN-D01
spec: SPEC-D01
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D01

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Bản offline kèm WebView2; portable chạy offline khi đã có WebView2; installer chuẩn chỉ cần mạng khi thiếu WebView2 |
| 2.1–2.2 Không phá hủy | Đạt | Gỡ cài không bao giờ đụng ảnh/sidecar/preset người dùng; chỉ dọn dữ liệu máy xác minh được ở vị trí mặc định và có xác nhận |
| 5.1 Không hardcode chuỗi | Đạt | Chuỗi NSIS sinh từ `locales/*.json` (`common.installer.*`); MessageBox WebView2 nhúng chuỗi từ locale lúc build |
| 8.2 LGPL LibRaw | Đạt | `libraw.dll` thay được, kèm license, thông tin nguồn và hướng dẫn thay DLL trong `licenses/LibRaw/` |
| 8.4 THIRD_PARTY_NOTICES | Đạt (phụ thuộc D07) | `check-bundle` fail nếu thiếu đầu ra D07 trong `licenses/` |
| 10 Test-first | Đạt | Manifest + smoke test viết trước khi đổi cấu hình bundle; resolver đường dẫn portable có unit test |
| 12.1 Không panic | Đạt | Thiếu WebView2 → MessageBox + mã 3; smoke test bắt thoát im lặng |
| 12.3 Ký số | Thuộc D02 | D01 sinh artefact chưa ký; `signCommand` để trống tới D02 |

## 2. Thiết kế
### 2.1 Tệp và vị trí
```
crates/literaw-app/
  tauri.conf.json                # bundle chung (dev/smoke)
  tauri.release.conf.json        # override release: payload đầy đủ, giữ identifier
  tauri.offline.conf.json        # override: webviewInstallMode offlineInstaller, tên tệp -offline-setup
  installer/installer.nsi        # template Tauri ghim với thay đổi cần cho hợp đồng D01
  installer/hooks.nsh            # contracts/installer-hooks.nsh
  installer/lang/{vi,en}.nsh     # SINH TỰ ĐỘNG từ locales (không sửa tay)
  src/paths.rs                   # AppPaths: installed vs portable (REQ-D01-16)
  src/shell/{open_paths,single_instance}.rs # tái dùng luồng argv của U01
  src/smoke.rs                   # --smoke-test: LibRaw decode + ORT CPU session → JSON
  src/webview_check.rs           # dò WebView2 trước khi dựng Tauri; MessageBox Win32
tools/installer-lang/            # TS: locales → installer/lang/*.nsh (pnpm installer:lang)
scripts/
  stage-runtime.ps1              # chép DLL LibRaw, codec, CRT và ORT/DirectML vào resources
  check-bundle.ps1               # giải nén 7z, so manifest + sha256, dumpbin /dependents
  check-size.ps1                 # ngân sách DEC-125
  make-portable.ps1              # zip portable + SHA256SUMS.txt
  install-smoke.ps1              # /S cài, --smoke-test, gỡ /S
```

### 2.2 Luồng build trong `release.yml` (job `build`)
```mermaid
flowchart LR
  A["Tag + toolchain ghim, windows-2022"] --> B["Build route B và stage runtime"]
  B --> C["Tauri build (chuẩn + offline)"]
  C --> D["Đặt tên và lưu từng setup ở dist/ trước khi build biến thể tiếp"]
  D --> E["Kiểm payload và smoke cài"]
  E --> F["Zip portable từ cùng payload; kiểm bundle và ngân sách"]
  F --> G["SHA256SUMS.txt + upload artefact nội bộ"]
```
- Giữ job `models` chạy thủ công đã merge. Job `build` chạy theo tag, dùng canary `win-nsis-smoke.yml` trên `windows-latest` cho bản chuẩn. `tauri.offline.conf.json` chồng lên cấu hình release chung.
- D02 tích hợp ký theo DEC-131: ký DLL dự án trước khi bundle, exe/uninstaller trong lúc bundle, rồi setup. Zip dùng đúng exe/DLL trong bản cài cùng tag; D03 tiếp tục với artefact updater. D01 xuất artefact nội bộ chưa ký.
- Dùng `packaging/bundle-manifest.json` (bản triển khai từ contract) làm nguồn danh sách tệp cho stage, kiểm bundle và portable. So SHA-256 từ stage/nguồn build độc lập dựa trên payload thực tế trước khi sinh checksum phân phối.

### 2.3 Bộ tệp runtime và nạp DLL
| Nhóm | Vị trí trong `$INSTDIR` | Cách nạp | Nguồn |
|---|---|---|---|
| `libraw.dll`, `libz.dll`, `jpeg62.dll`, `turbojpeg.dll`, `spng.dll` | gốc (cạnh exe) | DLL LibRaw route B và runtime codec theo DEC-051; đối chiếu import thực tế | ADR-011, DEC-051, CHG-0025 |
| `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` | gốc | app-local (DEC-134) | `%VCToolsRedistDir%\x64\Microsoft.VC*.CRT` |
| `onnxruntime.dll`, `DirectML.dll` | `ort/` | `literaw_ai` `OrtBackend`, nạp `onnxruntime.dll` bằng đường dẫn tuyệt đối từ thư mục exe | NuGet ghim phiên bản/sha256, ADR-013 |
| `lensfun/`, `samples/`, `presets/`, `resources/models/models.lock.json` | thư mục con | giữ layout resource đang dùng; lock v2 lấy từ `models/models.lock.json` | DEC-057, SPEC-U07, SPEC-L01, SPEC-M02 |
| `licenses/` | thư mục con | HTML/TXT/JSON, văn bản license và thông tin nguồn LibRaw | SPEC-D07, DEC-149 |

`check-bundle` dùng allowlist DLL hệ thống trong manifest và kiểm import đệ quy. Nếu gói ORT thực tế cần DLL phụ, cập nhật manifest trước khi qua gate, rồi kiểm trên VM không có DLL vendor sẵn. T-D01-02 xác minh và ghi hash nguồn cho runtime tải ngoài; thiếu pin hoặc pin sai thì build release fail.

### 2.4 Template và hook NSIS
- Baseline là template của CLI Tauri ghim trong `pnpm-lock.yaml`. `installMode: both` giữ hai chế độ theo DEC-126. Template phải khởi động không nâng quyền, chỉ nâng quyền rõ ràng khi người dùng chọn per-machine tương tác. `/S` và `/P` per-machine yêu cầu đã nâng quyền. Giữ `SHCTX` đúng cả khi nâng cấp/gỡ và giữ giá trị `/D=` theo quy ước NSIS. T-D01-01 thử sớm với tài khoản Standard User.
- Kiểm tra phiên bản, tiến trình app và WebView2 trước khi tạo/ghi `$INSTDIR`. Template phải chặn xoá AppData chung của Tauri (kể cả `/DELETEAPPDATA`) và tự dọn theo danh sách an toàn của REQ-D01-12. T-D01-07 kiểm thử hook cùng template.
- Dùng hook `NSIS_HOOK_POSTINSTALL` và contract CLI để ghi liên kết RAW+DNG. `/NOASSOC` ưu tiên hơn lựa chọn đã lưu và gỡ mục cũ của app; nếu chưa lưu thì hỏi một lần (mặc định Có), chế độ không tương tác mặc định Có. Gỡ chỉ xoá ProgID và từng giá trị OpenWith/menu thuộc LiteRAW. `bundle.fileAssociations` không dùng (DEC-133).

### 2.5 Mở tệp và smoke test
- Tái dùng `shell::single_instance`, `PendingPaths` và IPC `AppOpenPaths`. Cold start giữ đường dẫn đến khi shell gửi `app://open-paths-ready`; lần gọi tiếp giải đường dẫn theo CWD của lần gọi đó. Kiểm mở ảnh thật theo `lib_open_path` rồi luồng `dev_open_image` của U01/U02/U04; dùng toast `common.shell.drop.unsupported` đã có. T-D01-08 đưa `imageId` từ `lib_open_path` vào cùng điểm mở ảnh mà U04 dùng cho Library và xác minh preview thật trên bản cài.
- `--smoke-test <file>` chạy trước Tauri, telemetry và single-instance. Dùng `literaw_raw::{RawSource, RawDecoder, LibRawDecoder}` mở chỉ đọc và decode fixture DNG Bayer, tạo session CPU bằng `OrtBackend` với model identity tự tạo, nhúng cho smoke và nằm ngoài model registry sản phẩm. Không tải model. Ghi JSON `{version, libraw:{ok,dims}, ort:{cpu:{ok}}, elapsed_ms}` ra stdout (spec CLI mô tả cách chạy CI), mã 0/10/11. Giữ dispatch riêng của `--crash-monitor` và `--thumb-decoder`.

### 2.6 Portable (`AppPaths`)
- Dùng một bộ phân giải `AppPaths` theo `contracts/portable-layout.md` trước bootstrap để cấp root roaming, root local và WebView2. Tái dùng mặc định hiện có, đưa đường dẫn tới SettingsStore, F06 (kể cả crash monitor), Library, queue, M02, preset/profile/LUT, onboarding và D04 khi tích hợp. Bản cài tôn trọng cấu hình thư mục U09. Portable giữ trạng thái do app quản lý dưới `.\data\`; vô hiệu thao tác đổi vị trí dữ liệu ra ngoài root portable. Tệp ảnh, sidecar và export theo đường dẫn người dùng, theo hợp đồng riêng.
- Đặt `WebviewWindowBuilder::data_directory` ngay khi tạo WebView đầu tiên. Thăm dò WebView2 trước khi mở WebView hay gắn crash handler; thiếu runtime → MessageBox vi/en, mã 3. Thư mục portable không ghi được → MessageBox vi/en, mã 4.
- Chuyển các chỗ hiện đọc AppData trực tiếp trên đường sản phẩm sang `AppPaths` trong T-D01-04. Kiểm tra cả tiến trình con và đường khởi động trước Tauri trên Windows.

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| NSIS qua Tauri trên `windows-latest` (chọn — ADR-009) | Ký được, MSVC thật, cùng chuỗi với updater |
| MSI/WiX | Không 1.0 (ADR-009) |
| `bundle.fileAssociations` của Tauri | Loại — có thể chiếm mặc định (DEC-133) |
| Component page NSIS tuỳ biến (checkbox liên kết) | Dùng MessageBox một lần và nhớ lựa chọn; giới hạn thay đổi template ở hành vi cần cho v1 |
| Cài VC++ Redistributable (vc_redist.x64.exe) | Cần admin → trái NFR-028; chọn CRT app-local (DEC-134) |
| CRT tĩnh `+crt-static` | LibRaw DLL vẫn cần CRT động (route B, `/MD`); trộn CRT tĩnh/động rủi ro heap → loại |
| Portable chung thư mục dữ liệu với bản cài | Loại — phá tính di động, ghi registry WebView2 |

## 3. Contracts
- `contracts/tauri.bundle.conf.json`, `contracts/installer-hooks.nsh`, `contracts/bundle-manifest.json` (+ `.schema.json`), `contracts/installer-cli.md`, `contracts/portable-layout.md`, `contracts/installer-test-matrix.md`, `contracts/ci/release-build.yml`.
- i18n: nhóm `common.installer.*` (spec §6). IPC dùng `app://open-paths` và `app://open-paths-ready` đã có. Không thêm trường vào `AppState` hay mã lỗi IPC.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Sinh `installer/lang/*.nsh` từ locale (escape `$`, `"`, xuống dòng; đủ key) | TC-UNIT-PKG-001 |
| Unit | Phân tích argv (đường dẫn Unicode, dấu ngoặc, cờ lẫn tệp), chuyển tiếp single-instance | TC-UNIT-PKG-002 |
| Unit | `AppPaths::resolve` installed/portable/ổ chỉ đọc; luồng khởi động thiếu WebView2 | TC-UNIT-PKG-003 |
| Integration (CI Windows) | Đồng bộ phiên bản + build; `check-bundle`; smoke test cài im lặng | TC-INT-PKG-001, TC-INT-PKG-002, TC-INT-PKG-003 |
| E2E (VM + CI) | Ma trận `contracts/installer-test-matrix.md` | TC-E2E-PKG-001 … TC-E2E-PKG-010 |
| Perf | Kích thước artefact, dung lượng sau cài | TC-PERF-PKG-001 |

VM: Hyper-V snapshot sạch (ENV-VM-CLEAN, `01_TEST_STRATEGY`) Win10 22H2, Win11 23H2, Win11 24H2; script `tools/installer-e2e/*.ps1` chạy được cả trên runner và VM; kết quả xuất JSON để dán vào `verification.md`.

## 5. Rollout
- Canary chạy bundle chuẩn và smoke. Job tag chạy thêm offline và portable; ma trận client ghi kết quả theo từng hàng trong `verification.md`. Bản D01 dùng trong CI/QA nội bộ; phân phối công khai qua D02 và cổng Legal của D07. Bản nội bộ dùng Publisher `LiteRAW Studio`. Publisher pháp lý và homepage chờ BLK-003.
- Giữ dữ liệu hoặc tuỳ chọn đã lưu khi nâng cấp tại chỗ. Giữ `app.literaw.studio` và đường dẫn dữ liệu bản cài theo DEC-132; kiểm trùng dữ liệu so với bản đã có. D03 tích hợp rollback/cập nhật, kể cả thông báo bản mới cho portable.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Tauri `both` dùng `Highest`; gỡ mặc định có nhánh xoá AppData | Cao | Sửa template ghim và xác minh per-user không UAC, SHCTX, vị trí hook/WebView2 và xoá an toàn trên VM ở T-D01-01/T-D01-07 |
| Runner Windows Server ≠ Win10/11 client | TB | Hàng WebView2 vắng/Standard User chỉ trên VM; CI chỉ chạy hàng phù hợp |
| CRT app-local lệch bản giữa exe và LibRaw | Thấp | Cùng toolset MSVC trong một job; smoke test + `dumpbin` |
| Dung lượng vượt 80 MB do ORT/DirectML (~40 MB) | TB | Nén lzma, chỉ stage phụ thuộc thực tế; báo xu hướng mỗi tag |
| SmartScreen/AV chặn bản chưa ký (RISK-010) | Cao | D02 ký trước phân phối; QA kiểm theo D02 |
