# Giao thức `literaw://thumb` và `literaw://preview` (SPEC-U02)

| Mục | Nội dung |
|---|---|
| Mục đích | Đưa thumbnail/ảnh nhúng tới `<img>` trong WebView2 không qua JSON/base64 |
| Trạng thái | Draft |
| Liên quan | `05_API_CONTRACTS.md` §13, `library_ipc.rs`, `index.sql`, SPEC-F04 (custom protocol, CSP), NFR-044 |

## 1. URL
| URL | Nội dung | Kiểu |
|---|---|---|
| `literaw://thumb/{imageId}/{size}?v={etag}` | Thumbnail 256 hoặc 1024 px cạnh dài | `image/jpeg` |
| `literaw://preview/{imageId}/{edge}?v={etag}` | Ảnh nhúng (P01) thu về `edge` ≤ 2560 px cho loupe/so sánh | `image/jpeg` |
- `imageId` theo REQ-U02-03; không bao giờ có đường dẫn trong URL.
- `etag` = 16 hex đầu của blake3(`src_size ‖ src_mtime ‖ sidecar_hash? ‖ source`) — đổi khi thumbnail đổi; UI thay `?v=` khi nhận `lib://thumb-ready`.

## 2. Phản hồi
| Tình huống | Mã | Thân | Header |
|---|---|---|---|
| Có trong cache, khóa hợp lệ | 200 | JPEG | `Cache-Control: private, max-age=31536000, immutable` (URL đã có `v=`), `ETag` |
| Chưa có / đang tạo | 200 | SVG placeholder ≤ 1 KB theo `kind` (RAW/JPEG/TIFF/PNG) | `Cache-Control: no-store`; core xếp job ưu tiên (1) và phát `lib://thumb-ready` khi xong |
| Lỗi đã biết (`images.error_code`) | 200 | SVG placeholder lỗi | `X-Literaw-Error: E_DECODE_CORRUPT` (UI hiển thị badge + tooltip `common.error.*`) |
| `imageId` không tồn tại | 404 | rỗng | — |
- Handler chạy async trên tokio, không chặn luồng main (01_ARCH §5); đọc SQLite qua pool đọc (WAL cho phép đọc song song với writer).
- CSP webview: thêm `img-src literaw: 'self' data:` (không `http:`/`https:`).

## 3. Ưu tiên & hủy
| Mức | Nguồn | Hủy khi |
|---|---|---|
| 1 | Ô đang hiển thị (`lib_set_viewport`) hoặc request `<img>` trực tiếp | đổi thư mục |
| 2 | ±2 màn hình quanh viewport | ra khỏi vùng ±4 màn hình hoặc đổi thư mục |
| 3 | Phần còn lại của thư mục (nền) | đổi thư mục |
| 4 | Thumbnail "đã chỉnh" (P11 render) | đổi thư mục; tạm dừng khi session Develop đang tương tác |
- Dedupe theo `(imageId, size)`; một job tạo cả 256 và 1024 từ cùng một lần đọc ảnh nhúng.
- Pool: `literaw-decoder` 1 tiến trình (RAM < 8 GB hoặc Tier C) hoặc 2 (còn lại); giải mã JPEG nhúng + resize + encode ở cpu-pool (rayon) của tiến trình chính.

## 4. Kích thước & chất lượng
- Thu nhỏ Lanczos3 trên sRGB 8-bit (thumbnail chỉ để chọn ảnh; không cam kết độ chính xác màu); JPEG q85, 4:2:0, có xoay orientation, không EXIF.
- 256 px dùng khi ô ≤ 256 px CSS × devicePixelRatio; 1024 px cho ô lớn, filmstrip HiDPI và trạng thái đầu của loupe.
