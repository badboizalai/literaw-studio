# Hợp đồng bản portable (SPEC-D01 REQ-D01-15, REQ-D01-16, REQ-D01-17)

## 1. Cấu trúc zip `LiteRAW-Studio_<semver>_x64-portable.zip`
```
LiteRAW Studio/
  literaw-studio.exe
  libraw.dll  libz.dll  jpeg62.dll
  vcruntime140.dll  vcruntime140_1.dll  msvcp140.dll
  ort/onnxruntime.dll  ort/DirectML.dll
  lensfun/…  presets/…  models.lock.json
  licenses/THIRD_PARTY_NOTICES.txt  licenses/LibRaw/…
  portable.flag                 # tệp rỗng — bật chế độ portable
  README-portable.txt           # vi trước, en sau (sinh từ locale installer.portable.readme)
  data/                         # KHÔNG có trong zip; app tạo khi chạy lần đầu
```
Binary trong zip **trùng sha256** với binary trong installer cùng tag (đã ký khi có SPEC-D02).

## 2. Phân giải thư mục (`AppPaths::resolve`)
| Trường | Bản cài | Portable |
|---|---|---|
| `config` (settings.json) | `%APPDATA%\LiteRAW` | `.\data\config` |
| `license` | `%APPDATA%\LiteRAW\license.lic` | `.\data\config\license.lic` |
| `presets_user` | `%APPDATA%\LiteRAW\presets` | `.\data\presets` |
| `cache` | `%LOCALAPPDATA%\LiteRAW\cache` | `.\data\cache` |
| `models` | `%LOCALAPPDATA%\LiteRAW\models` | `.\data\models` |
| `logs` / `crash` | `%LOCALAPPDATA%\LiteRAW\{logs,crash}` | `.\data\{logs,crash}` |
| `webview_data` | `%LOCALAPPDATA%\LiteRAW\webview` | `.\data\webview` |
Quy tắc: chế độ portable ⇔ `exe_dir\portable.flag` tồn tại (kiểm một lần khi khởi động). Không có biến môi trường ghi đè trong bản prod. Mọi module (F06, U09, M02, D04, U02) lấy đường dẫn qua `AppPaths`, không tự ghép.

## 3. Hành vi khác biệt ở chế độ portable
| Hành vi | Portable |
|---|---|
| Registry | Không ghi (không liên kết tệp, không khoá Uninstall) |
| Updater (SPEC-D03) | Chỉ thông báo + link tải zip; không tải/không cài |
| Thư mục `.\data\` không ghi được (ổ chỉ đọc, quyền) | MessageBox song ngữ, thoát mã 4 — không rơi về `%APPDATA%` |
| Thiếu WebView2 Runtime | MessageBox song ngữ (`installer.webview2.missing_runtime`), thoát mã 3 |
| Đường dẫn chứa tiếng Việt/khoảng trắng | Hỗ trợ (NFR-027) |
| `app_get_state().portable` | `true` |
