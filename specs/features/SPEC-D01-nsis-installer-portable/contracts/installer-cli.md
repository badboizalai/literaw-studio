# Hợp đồng dòng lệnh & registry — installer/uninstaller (SPEC-D01)

Nguồn: REQ-D01-02, -10, -12, -13, -14, -21; DEC-126, DEC-132, DEC-133. Tham số chuẩn NSIS/Tauri phải kiểm lại với phiên bản Tauri ghim (T-D01-01).

## 1. Tham số installer `LiteRAW-Studio_<v>_x64[-offline]-setup.exe`
| Tham số | Ý nghĩa | Ghi chú |
|---|---|---|
| `/S` | Im lặng hoàn toàn | Liên kết tệp = Có (trừ `/NOASSOC`); per-user trừ khi kèm `/ALLUSERS` |
| `/P` | Passive (thanh tiến trình, không hỏi) | Dùng bởi updater SPEC-D03; giữ lựa chọn liên kết cũ |
| `/D=<path>` | Thư mục cài | Phải là tham số cuối, không ngoặc kép (quy ước NSIS); hỗ trợ Unicode |
| `/ALLUSERS` / `/CURRENTUSER` | Ép chế độ cài | `/ALLUSERS` cần admin; thiếu quyền → mã 4 |
| `/NOASSOC` | Không đăng ký "Mở bằng LiteRAW" | Ghi `FileAssoc=0` |
| `/UPDATE` | Do updater truyền | Không hỏi gỡ dữ liệu, không hiện trang chào |
| `/ROLLBACK` | Do app truyền khi rollback cục bộ (SPEC-D03, DEC-129) | Cho phép hạ cấp đúng 1 phiên bản không hỏi; chỉ hợp lệ kèm `/P /UPDATE`; installer kiểm phiên bản đích = phiên bản trước đó ghi trong `Software\LiteRAW\Installer\PreviousVersion` |

## 2. Mã thoát
| Mã | Ý nghĩa |
|---|---|
| 0 | Thành công |
| 1 | Người dùng huỷ / lỗi chung NSIS |
| 2 | Bị chặn hạ cấp (phiên bản cài < phiên bản đang có, chế độ im lặng) |
| 3 | WebView2 không cài được (bootstrapper lỗi/offline) — không ghi `$INSTDIR` |
| 4 | Thiếu quyền (per-machine không có admin; thư mục đích không ghi được) |
App (`literaw-studio.exe`): 0 bình thường; 3 thiếu WebView2 Runtime; 4 thư mục dữ liệu portable không ghi được; 10/11 smoke test lỗi LibRaw/ORT.

## 3. Uninstaller `uninstall.exe`
| Tham số | Hành vi |
|---|---|
| (không) | Hỏi xoá cache/model/log/crash/webview (mặc định **Không**) |
| `/S` | Không hỏi, **giữ toàn bộ dữ liệu người dùng** |
| `/UPDATE` | Gọi trong nâng cấp: không hỏi, giữ dữ liệu, giữ khoá `FileAssoc` |

## 4. Khoá registry do app ghi (`SHCTX` = HKCU khi per-user, HKLM khi per-machine)
| Khoá | Giá trị | Gỡ khi uninstall |
|---|---|---|
| `Software\Microsoft\Windows\CurrentVersion\Uninstall\<identifier>` | DisplayName, DisplayVersion, Publisher, URLInfoAbout, EstimatedSize, UninstallString | Có |
| `Software\LiteRAW\Installer` | `FileAssoc` = `0`/`1`; `PreviousVersion` (ghi khi nâng cấp) | Có (trừ `/UPDATE`) |
| `Software\Classes\LiteRAW.Raw` | ProgID, DefaultIcon, `shell\open\command` | Có |
| `Software\Classes\.<ext>\OpenWithProgids` | giá trị `LiteRAW.Raw` (REG_NONE) | Chỉ xoá **giá trị** của app |
| `Software\Classes\SystemFileAssociations\.<ext>\shell\LiteRAW` | menu chuột phải | Có |
| **Không bao giờ ghi** | `Software\Classes\.<ext>` `(Default)`; `...\Explorer\FileExts\.<ext>\UserChoice`; `.xmp` | — |
`<ext>` ∈ {raf, arw, cr2, cr3, nef, nrw, rw2, orf, dng}.

## 5. Thư mục dữ liệu (DEC-132) — bản cài
| Đường dẫn | Nội dung | Khi gỡ |
|---|---|---|
| `%APPDATA%\LiteRAW\settings.json`, `license.lic`, `presets\` (người dùng) | cấu hình roaming | **Giữ** |
| `%LOCALAPPDATA%\LiteRAW\{cache,models,logs,crash,webview}` | dữ liệu máy | Hỏi (mặc định giữ) |
| Ảnh, `*.literaw.json` | cạnh ảnh gốc | **Không bao giờ chạm** |
