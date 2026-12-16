# 02 — Đóng gói Windows
- **Mục đích**: Chi tiết installer NSIS, portable, ký code, versioning.
- **Chủ sở hữu**: QA/Release Engineer. **Trạng thái**: Draft
- **Liên kết**: `01_CI_CD.md`, `03_AUTO_UPDATE.md`, `../11-legal/01_THIRD_PARTY_LICENSES.md`

## 1. Quyết định chính
| Chủ đề | Quyết định | Lý do |
|---|---|---|
| Installer | NSIS (`.exe`) | Cross-compile được; hỗ trợ `perUser`, ngôn ngữ tuỳ biến |
| Chế độ cài | Mặc định **per-user** (`%LOCALAPPDATA%\Programs\LiteRAW Studio`), tuỳ chọn per-machine | Không cần admin, updater ghi được; photographer studio có thể chọn per-machine |
| WebView2 | `downloadBootstrapper` (mặc định), bản offline: `offlineInstaller` | Win10/11 thường đã có; bản offline cho studio không Internet |
| Ngôn ngữ installer | Vietnamese, English | Tauri NSIS `languages` |
| LibRaw | **DLL động** `libraw.dll` đi kèm | Tuân thủ LGPL (cho phép người dùng thay DLL) |
| ONNX Runtime | `onnxruntime.dll`, `onnxruntime_providers_shared.dll`, `DirectML.dll` | Đặt trong `resources/ort/` |
| Model AI | **Lazy download** về `%LOCALAPPDATA%\LiteRAW\models` + kiểm SHA256 | Giữ installer nhỏ |

## 2. `tauri.conf.json` — phần bundle
```json
{
  "productName": "LiteRAW Studio",
  "version": "1.0.0",
  "identifier": "vn.literaw.studio",
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "publisher": "LiteRAW (TBD pháp nhân)",
    "copyright": "© 2026 LiteRAW",
    "category": "Photography",
    "shortDescription": "Chỉnh ảnh RAW nhẹ, đẹp chuẩn Á",
    "icon": ["icons/32x32.png","icons/128x128.png","icons/icon.ico"],
    "resources": {
      "resources/ort/*": "ort/",
      "resources/libraw/libraw.dll": "libraw.dll",
      "resources/lensfun/*": "lensfun/",
      "resources/presets/*": "presets/",
      "resources/models.lock.json": "models.lock.json",
      "licenses/*": "licenses/"
    },
    "fileAssociations": [
      { "ext": ["raf"], "name": "Fujifilm RAW", "description": "Fujifilm RAF", "role": "Editor" },
      { "ext": ["arw"], "name": "Sony RAW", "role": "Editor" },
      { "ext": ["cr2","cr3"], "name": "Canon RAW", "role": "Editor" },
      { "ext": ["nef","nrw"], "name": "Nikon RAW", "role": "Editor" },
      { "ext": ["rw2"], "name": "Panasonic RAW", "role": "Editor" },
      { "ext": ["orf"], "name": "Olympus RAW", "role": "Editor" },
      { "ext": ["dng"], "name": "Adobe DNG", "role": "Editor" }
    ],
    "windows": {
      "nsis": {
        "installMode": "both",
        "languages": ["Vietnamese", "English"],
        "displayLanguageSelector": true,
        "installerIcon": "icons/icon.ico",
        "installerHooks": "installer/hooks.nsh",
        "compression": "lzma",
        "startMenuFolder": "LiteRAW Studio"
      },
      "webviewInstallMode": { "type": "downloadBootstrapper", "silent": true },
      "signCommand": null,
      "digestAlgorithm": "sha256",
      "timestampUrl": "http://timestamp.acs.microsoft.com"
    },
    "createUpdaterArtifacts": true
  },
  "plugins": {
    "updater": {
      "pubkey": "<MINISIGN_PUBLIC_KEY_BASE64>",
      "endpoints": ["https://updates.literaw.vn/{{channel}}/{{target}}/{{current_version}}"],
      "windows": { "installMode": "passive" }
    }
  }
}
```
Lưu ý: không nên để định dạng RAW làm app mặc định tự động — Windows 10/11 không cho cài đè mặc định không có người dùng xác nhận; ta chỉ đăng ký "Open with". Với `installMode: both`, hộp thoại hỏi per-user/per-machine.

Bản offline WebView2 (studio không có mạng): dùng config override `tauri.offline.conf.json` với `"webviewInstallMode": {"type":"offlineInstaller"}` (+~120 MB).

## 3. NSIS hooks (`installer/hooks.nsh`)
Menu chuột phải "Mở bằng LiteRAW" + dọn dẹp khi gỡ.

```nsis
!macro NSIS_HOOK_POSTINSTALL
  ; Context menu cho từng đuôi RAW (HKCU nếu per-user, HKLM nếu per-machine)
  !define EXTS "raf;arw;cr2;cr3;nef;nrw;rw2;orf;dng"
  StrCpy $R0 "${EXTS}"
  ${Do}
    ${StrTok} $R1 $R0 ";" "0" "1"
    ${If} $R1 == ""
      ${Break}
    ${EndIf}
    WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.$R1\shell\LiteRAW" "" "$(OpenWithLiteRAW)"
    WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.$R1\shell\LiteRAW" "Icon" '"$INSTDIR\literaw-studio.exe",0'
    WriteRegStr SHCTX "Software\Classes\SystemFileAssociations\.$R1\shell\LiteRAW\command" "" '"$INSTDIR\literaw-studio.exe" "%1"'
    ${StrTok} $R0 $R0 ";" "1" "1"
  ${Loop}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; xoá khoá registry ngữ cảnh
  DeleteRegKey SHCTX "Software\Classes\SystemFileAssociations\.raf\shell\LiteRAW"
  ; ... lặp cho các đuôi còn lại
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Hỏi người dùng có xoá dữ liệu (cache, model, log) không
  MessageBox MB_YESNO|MB_ICONQUESTION "$(RemoveUserData)" IDNO skip
    RMDir /r "$LOCALAPPDATA\LiteRAW\cache"
    RMDir /r "$LOCALAPPDATA\LiteRAW\models"
    RMDir /r "$APPDATA\LiteRAW\logs"
  skip:
  ; KHÔNG bao giờ xoá sidecar .literaw.json cạnh ảnh gốc của người dùng
!macroend

LangString OpenWithLiteRAW ${LANG_VIETNAMESE} "Mở bằng LiteRAW"
LangString OpenWithLiteRAW ${LANG_ENGLISH}    "Open with LiteRAW"
LangString RemoveUserData  ${LANG_VIETNAMESE} "Xoá cache, model AI và log? (Ảnh và file .literaw.json của bạn sẽ được giữ nguyên.)"
LangString RemoveUserData  ${LANG_ENGLISH}    "Delete cache, AI models and logs? (Your photos and .literaw.json files are kept.)"
```
(Cú pháp hook/`StrTok` cần kiểm chứng với phiên bản Tauri v2 hiện hành khi implement — **cần xác minh trên thực tế**.)

## 4. Gỡ cài đặt — checklist
| Mục | Xoá? |
|---|---|
| `$INSTDIR`, shortcuts, registry file assoc/context menu | Có |
| Cache thumbnail, model, log | Hỏi |
| Giấy phép (license.dat) | Giữ (hỏi) để kích hoạt lại dễ |
| Sidecar `.literaw.json`, ảnh | **Không bao giờ** |

## 5. Biến thể Portable (zip)
- Nội dung: `literaw-studio.exe`, DLL, `resources/`, file rỗng `portable.flag`.
- Khi có `portable.flag`: dữ liệu (config, cache, log, models) ghi vào `.\data\` thay vì `%APPDATA%`; tắt auto-update tự cài (chỉ thông báo); không đăng ký file association.
- Phân phối: `LiteRAW-Studio_1.0.0_x64-portable.zip` + SHA256. Cần WebView2 runtime sẵn có (kiểm tra khi khởi động, hướng dẫn cài nếu thiếu).

## 6. Ngân sách dung lượng
| Thành phần | Mục tiêu |
|---|---|
| App exe + web assets | ≤ 25 MB |
| LibRaw + lensfun DB | ≤ 8 MB |
| ONNX Runtime + DirectML | ≤ 35 MB |
| Preset/LUT/trend pack | ≤ 15 MB |
| **Installer (nén)** | **≤ 70 MB** (không gồm model) |
| Model AI (tải sau) | 20–150 MB/model |
CI fail nếu installer vượt 80 MB (script `scripts/check-size.ps1`).

## 7. SmartScreen
- Cert OV: cần tích luỹ uy tín (vài trăm–nghìn lượt tải sạch); EV: SmartScreen reputation gần như tức thì (theo chính sách trước đây — **cần xác minh vì Microsoft đã thay đổi cách đánh giá**). Azure Trusted Signing cũng cho phép dựng danh tiếng nhanh.
- Giảm cảnh báo: luôn ký + timestamp; tên file ổn định; không đóng gói nén lạ; nộp mẫu sạch cho Microsoft Security Intelligence nếu bị false-positive; gửi file cho các AV lớn (Defender, Kaspersky, Bkav, BitDefender) trước khi phát hành.
- Phương án nếu chưa có cert ở Beta: hướng dẫn người dùng "More info → Run anyway" trong user guide, và cung cấp SHA256.

## 8. Các bước ký code
1. Đăng ký tổ chức/cá nhân với CA hoặc Azure Trusted Signing (xác minh danh tính, mất 1–4 tuần) — blocker lịch trình.
2. Tạo certificate profile; cấp quyền `Trusted Signing Certificate Profile Signer` cho service principal CI.
3. CI ký `*-setup.exe` (và `literaw-studio.exe` bên trong nếu muốn ký 2 lớp — ký exe trước khi NSIS đóng gói qua `signCommand`).
4. Xác minh: `signtool verify /pa /v setup.exe`.
5. Ký minisign cho updater (độc lập Authenticode).

## 9. Versioning (SemVer)
`MAJOR.MINOR.PATCH[-beta.N]`. Nguồn sự thật: `Cargo.toml` workspace `[workspace.package] version`; script đồng bộ vào `tauri.conf.json` và `package.json` (`cargo release`/`scripts/bump.mjs`). Windows file version: `MAJOR.MINOR.PATCH.BUILD` (BUILD = số run CI). Tag: `v1.2.3`, `v1.3.0-beta.2`. Định dạng sidecar có `schema_version` riêng, tăng độc lập (migration tự động, tương thích ngược).

## 10. Cross-compile từ WSL (chỉ cho dev)
Chuẩn bị:
```bash
rustup target add x86_64-pc-windows-msvc
```
```bash
cargo install --locked cargo-xwin
```
```bash
sudo apt install -y nsis lld llvm clang
```
Build NSIS (chưa ký):
```bash
pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
```
Giới hạn:
- LibRaw/C++ phải build cho target MSVC: dùng feature `rawler-backend` khi cross-compile, hoặc tải sẵn `libraw.dll` + import lib prebuilt (build một lần trên CI, lấy từ artifact).
- Không ký code được; không chạy được test GPU/DirectML; không phải bản phát hành.
- Chạy thử `.exe` qua WSL interop (`/mnt/c/...`) hoặc copy sang Windows.
- **Bản phát hành chỉ build trên windows-latest.**
