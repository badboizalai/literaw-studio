# Hợp đồng dòng lệnh & registry — installer/uninstaller (SPEC-D01)

Nguồn: REQ-D01-02, REQ-D01-10, REQ-D01-12, REQ-D01-13, REQ-D01-14, REQ-D01-21; DEC-126, DEC-132, DEC-133. T-D01-01 kiểm template với Tauri CLI ghim.

## 1. Installer `LiteRAW-Studio_<v>_x64[-offline]-setup.exe`

| Tham số | Ý nghĩa | Ghi chú |
|---|---|---|
| `/S` | Im lặng hoàn toàn | Mặc định per-user, giữ chế độ và lựa chọn liên kết của bản cùng phạm vi đã cài; cài mới mặc định liên kết |
| `/P` | Thanh tiến trình và không hỏi | Cùng quy tắc cài và liên kết như `/S`; D03 dùng khi cập nhật |
| `/D=<path>` | Thư mục cài | Tham số cuối, không ngoặc kép (NSIS), hỗ trợ Unicode; dùng cùng chế độ đã chọn |
| `/ALLUSERS` / `/CURRENTUSER` | Chọn phạm vi cài | Chỉ per-machine cần admin. Với `/S` hoặc `/P`, caller phải đã nâng quyền để cài per-machine; thiếu quyền → mã 4 |
| `/NOASSOC` | Tắt "Mở bằng LiteRAW" | Lưu `FileAssoc=0` và xoá riêng mục LiteRAW đã đăng ký trong phạm vi cài |
| `/UPDATE`, `/ROLLBACK` | Tích hợp của D03 | D01 giữ dữ liệu và lựa chọn liên kết trong luồng nâng cấp. Hạ cấp không tương tác bị chặn ở D01; ngoại lệ `/P /UPDATE /ROLLBACK` chỉ tích hợp ở D03 cho một phiên bản, bằng installer đã ký theo DEC-129 |

Template phải kiểm quyền, downgrade, tiến trình đang chạy và WebView2 trước khi tạo hoặc ghi `$INSTDIR`. Per-user tương tác không hiện UAC. Per-machine tương tác yêu cầu nâng quyền sau khi chọn. Hạ cấp tương tác cần xác nhận.

## 2. Mã thoát

| Mã | Installer/uninstaller |
|---|---|
| 0 | Thành công |
| 1 | Người dùng huỷ, tiến trình app còn chạy trong chế độ không tương tác, hoặc lỗi chung |
| 2 | Installer chặn hạ cấp trong chế độ không tương tác |
| 3 | Installer không cài được WebView2; giữ nguyên thư mục đích, chế độ không tương tác trả lỗi mà không mở hộp thoại |
| 4 | Thiếu quyền hoặc thư mục đích không ghi được |

App (`literaw-studio.exe`): mã 3 nếu thiếu WebView2, mã 4 nếu không ghi được dữ liệu portable. `--smoke-test <file>` trả 0 khi thành công, 10 nếu RAW lỗi, 11 nếu ORT lỗi. Lệnh smoke ghi UTF-8 JSON trên stdout; script Windows chạy tiến trình trực tiếp, thu stdout/mã thoát và fail nếu timeout, thiếu JSON hoặc sai kích thước dự kiến. Mã tiến trình này độc lập với ErrorCode IPC.

## 3. Uninstaller `uninstall.exe`

| Tham số | Hành vi |
|---|---|
| (không) | Hỏi xác nhận dọn dữ liệu máy thuộc danh sách §5 của tài khoản đang gỡ (mặc định Không) |
| `/S`, `/P` | Giữ toàn bộ dữ liệu người dùng, không hỏi |
| `/UPDATE` | Giữ toàn bộ dữ liệu và lựa chọn FileAssoc trong nâng cấp |
| `/DELETEAPPDATA` | Không kích hoạt xoá dữ liệu; bỏ xử lý chung của template Tauri |

Bỏ tuỳ chọn xoá AppData chung của Tauri. Chỉ xoá tệp thuộc payload đã cài và thư mục trống, giữ các tệp thêm vào `$INSTDIR`. Khi người dùng đồng ý dọn dữ liệu máy, xác minh tệp thuộc app và nằm trong gốc vật lý mặc định. Bỏ qua gốc hoặc mục con dạng reparse point, đường dẫn không xác minh được, thư mục đã di chuyển trong U09 và dữ liệu của tài khoản khác.

## 4. Khoá registry (SHCTX)

SHCTX là HKCU cho per-user và HKLM cho per-machine. Giữ `identifier = app.literaw.studio` và tên sản phẩm LiteRAW Studio.

| Khoá | Giá trị | Gỡ khi uninstall |
|---|---|---|
| `Software\Microsoft\Windows\CurrentVersion\Uninstall\LiteRAW Studio` | DisplayName, DisplayVersion, Publisher, EstimatedSize, UninstallString; URLInfoAbout khi BLK-003 chốt | Có |
| `Software\LiteRAW\Installer` | `FileAssoc` = `0`/`1` | Có (trừ nâng cấp) |
| `Software\Classes\LiteRAW.Raw` | ProgID, DefaultIcon, `shell\open\command` | Có |
| `Software\Classes\.<ext>\OpenWithProgids` | giá trị `LiteRAW.Raw` (REG_NONE) | Chỉ xoá giá trị của app |
| `Software\Classes\SystemFileAssociations\.<ext>\shell\LiteRAW` | menu chuột phải | Có |

`<ext>` ∈ {raf, arw, cr2, cr3, nef, nrw, rw2, orf, dng}. Giữ giá trị mặc định của `.<ext>`, `UserChoice` và mọi khoá `.xmp` nguyên vẹn.

## 5. Dữ liệu bản cài (DEC-132)

| Đường dẫn | Khi gỡ |
|---|---|
| `%APPDATA%\LiteRAW` (settings và bản sao, license, preset, profile/LUT, onboarding) | Giữ |
| `%LOCALAPPDATA%\LiteRAW\{cache,models,logs,crash,webview}` | Chỉ dọn dữ liệu thuộc app ở vị trí mặc định khi có xác nhận theo §3 |
| `%LOCALAPPDATA%\LiteRAW\queue\queue.json`, các kho cục bộ còn lại, thư mục đã di chuyển | Giữ |
| Ảnh, `<file.ext>.literaw.json` và bản sao sidecar theo P13, tệp xuất của người dùng | Giữ ở mọi vị trí |
