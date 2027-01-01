# Hợp đồng bản portable (SPEC-D01 REQ-D01-15, REQ-D01-16, REQ-D01-17)

## 1. Cấu trúc zip `LiteRAW-Studio_<semver>_x64-portable.zip`

```text
LiteRAW Studio/
  literaw-studio.exe
  libraw.dll  libz.dll  jpeg62.dll  turbojpeg.dll  spng.dll
  vcruntime140.dll  vcruntime140_1.dll  msvcp140.dll
  ort/onnxruntime.dll  ort/DirectML.dll
  lensfun/…  presets/…  samples/…  resources/models/models.lock.json
  licenses/…                    # theo SPEC-D07
  portable.flag                 # tệp rỗng
  README-portable.txt           # vi trước, en sau; common.installer.portable.readme
```

Dùng payload ứng dụng của setup chuẩn theo manifest, với binary trùng sha256 ở cùng tag. App tạo `data/` lúc chạy lần đầu.

## 2. Phân giải thư mục (`AppPaths::resolve`)

| Nhóm | Bản cài (mặc định) | Portable |
|---|---|---|
| `config` (settings, license, onboarding, preset/profile/LUT người dùng) | `%APPDATA%\LiteRAW` | `.\data\config` |
| `data_local` (cache, models, logs, crash, queue, samples cục bộ) | `%LOCALAPPDATA%\LiteRAW` | `.\data` |
| `webview_data` | `%LOCALAPPDATA%\LiteRAW\webview` | `.\data\webview` |

Kiểm `portable.flag` cạnh exe một lần khi khởi động. Truyền đường dẫn đã phân giải cho các module và tiến trình con; bản cài tôn trọng override U09. Portable bỏ qua override lưu trữ nằm ngoài `.\data\` và chặn việc chọn nơi lưu trạng thái app ra ngoài gốc này. Sidecar vẫn ghi cạnh ảnh theo P13; export theo nơi người dùng chọn.

## 3. Hành vi portable

| Hành vi | Portable |
|---|---|
| Registry/AppData | App không ghi liên kết tệp, khoá Uninstall hay dữ liệu app ở AppData; kiểm cả WebView2 user data, bỏ qua thay đổi hệ thống do Windows tự ghi |
| Updater (SPEC-D03) | Chỉ thông báo và dẫn link tải zip; tích hợp trong D03 |
| `.\data\` không ghi được | MessageBox vi/en từ `common.installer.portable.not_writable`, mã 4; không fallback sang gốc dữ liệu bản cài |
| Thiếu WebView2 Runtime | MessageBox vi/en từ `common.installer.webview2.missing_runtime`, mã 3 trước khi gắn crash handler |
| Đường dẫn có dấu/khoảng trắng, ổ khác C: | Hỗ trợ theo NFR-027 |
