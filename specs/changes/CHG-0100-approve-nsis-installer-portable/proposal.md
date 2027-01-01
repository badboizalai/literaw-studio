---
id: CHG-0100
title: Duyệt SPEC-D01-nsis-installer-portable (đóng câu hỏi mở, Draft→Approved)
spec: SPEC-D01-nsis-installer-portable
status: Approved
owner: Tech Lead
---
# CHG-0100 — Duyệt SPEC-D01-nsis-installer-portable (Gate S1/S2)

Chủ dự án ủy quyền duyệt thiết kế trong phạm vi v1 theo tiền lệ CHG-0001 (`8dd2b61`). Spec v0.3 và plan v0.2 là `Approved`; danh sách task dùng trạng thái `Active` theo schema speclint, với từng task `Todo`. Phạm vi gồm ba artefact đã thiết kế (NSIS chuẩn, offline cho máy thiếu WebView2, portable), liên kết tệp FR-004/US-003 và kiểm runtime thật.

## 1. Câu hỏi mở

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q-D01-01 | Giữ DEC-125: chuẩn mục tiêu ≤ 70 MB và fail trên 80 MB, portable ≤ 85 MB, offline ≤ 230 MB, sau cài ≤ 200 MB. Dùng cùng ngưỡng cho AC, script kiểm và bằng chứng; tài liệu QA/NFR cũ chờ đợt đồng bộ. |
| Q-D01-02 | Giữ DEC-126: `both`, per-user mặc định không UAC, per-machine tuỳ chọn nâng quyền. Template CLI ghim dùng `Highest` và cần chỉnh để chỉ nâng quyền khi chọn per-machine. `/S` hoặc `/P` per-machine yêu cầu caller đã nâng quyền; xác minh bằng VM Standard User. |
| Q-D01-03 | Tái dùng `tauri-plugin-single-instance` đã merge qua U01 và dependency `windows` hiện có theo DEC-176. Bật tính năng `Win32_UI_WindowsAndMessaging` cho MessageBox native, giữ license gate khi triển khai. |
| Q-D01-04 | Giữ `app.literaw.studio` và tên `LiteRAW Studio` theo `crates/literaw-app/tauri.conf.json`; tránh đổi định danh dữ liệu. Publisher pháp lý và homepage vẫn thuộc BLK-003 trước phân phối công khai. |
| Q-D01-05 | Hoãn trang EULA/Privacy Policy riêng trong NSIS vì chưa có văn bản Legal duyệt. Tài liệu vi/en, notices, gói nguồn LibRaw và quyền tái phân phối vẫn qua cổng Legal của SPEC-D07. Nếu Legal yêu cầu thay đổi installer, cập nhật qua CHG trước phân phối. |
| Q-D01-06 | Áp DEC-133 và đúng đuôi RAW+DNG của P01. Chỉ ghi ProgID/OpenWith/menu của LiteRAW, giữ lựa chọn sau nâng cấp, `/NOASSOC` gỡ riêng mục LiteRAW. Giữ trình mở mặc định, `UserChoice` và `.xmp` nguyên vẹn. |
| Q-D01-07 | Theo DEC-134/NFR-022: Win10 22H2, Win11 23H2/24H2 và CRT app-local. Theo Q6 của SPEC-F01 và ADR-011: `windows-2022` cho release, `windows-latest` cho canary; kiểm UAC và WebView2 thiếu trên VM client. |

## 2. Đồng bộ hợp đồng và phạm vi

- Luồng Explorer dùng `AppOpenPaths`, `app://open-paths` và tín hiệu ready đã merge. Nối `imageId` từ `lib_open_path` vào luồng mở ảnh U04 đã merge và kiểm ảnh thật, giữ `app_get_state`, lỗi IPC và binding; không tạo Library tạm cho nhiều đối số trong v1. Smoke dùng decoder P01 và ORT CPU bằng fixture nội bộ, với mã thoát CLI riêng. P02–P05 không có đường dẫn params, kiểu hay node ID thuộc phạm vi D01; sidecar P13 vẫn cạnh ảnh và được giữ khi gỡ.
- Tên binary release là `literaw-studio.exe` qua `mainBinaryName`. Theo DEC-051/CHG-0025, đóng gói cả `turbojpeg.dll` và `spng.dll`; route B giữ zlib/JPEG. Dùng ORT 1.24.4 và DirectML 1.15.4 theo ADR-013. T-D01-02 điền pin thật và xác minh import trên output Windows. Giữ resource lensfun/samples/presets và đường model lock của app, xuất notices HTML/TXT/JSON từ D07. Chỉ thêm job installer vào `release.yml`; job model hiện hữu tiếp tục chạy thủ công.
- Dùng `common.installer.*` theo schema F05. Giữ dữ liệu người dùng mặc định, kể cả queue, cấu hình sao lưu và thư mục đã di chuyển. Vô hiệu xoá AppData chung trong template Tauri. Chỉ dọn allowlist dữ liệu app mặc định khi có xác nhận, không đi qua reparse point, không xoá đệ quy cả thư mục cài. Portable cô lập dữ liệu app và WebView2 trong `.\data\`; sidecar/export giữ hành vi bình thường. [Template Tauri CLI đã ghim](https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.13.1/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi), [NSIS RMDir](https://nsis.sourceforge.io/Reference/RMDir).
- Hoãn trang EULA/Privacy NSIS, shortcut Desktop riêng, Library tạm nhiều đối số và hộp thoại dọn queue sau v1. Nhóm theo người giữ hoãn theo U08. Ký, rollback/cập nhật, license và hạ tầng phân phối thuộc spec tương ứng; đặc biệt DEC-129 giữ ngoại lệ rollback một phiên bản từ installer đã ký trong D03. D01 sinh artefact chưa ký cho CI/QA nội bộ.

## 3. Rủi ro và bằng chứng chờ triển khai

- Cần kiểm template trên VM client để chứng minh per-user không UAC, per-machine đúng hive, WebView2 lỗi không tạo đích và gỡ không xoá nhầm dữ liệu. Cần payload release thật để xác nhận pin ORT/DirectML, các DLL codec/CRT, dung lượng, smoke và mở ảnh từ Explorer.
- `verification.md` còn Draft. Phát hành công khai còn chờ publisher/domain (BLK-003), chữ ký (BLK-004) và cổng Legal D07. Gate này ghi nhận phê duyệt thiết kế.
