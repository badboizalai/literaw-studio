---
id: SPEC-U02
title: Thư viện — duyệt thư mục (không catalog), cache thumbnail SQLite, sao/cờ/nhãn, lọc/sắp xếp, loupe, so sánh, thao tác tệp an toàn
status: Approved
version: 0.2
owner: Tech Lead (A) · Frontend/UX Engineer (R, UI) · Core Engineer (R, index/thumbnail) · QA (C) · UX (C)
refs:
  fr: [FR-003, FR-011, FR-012, FR-013, FR-014, FR-015, FR-018, FR-007, FR-016, FR-010, FR-009]
  us: [US-002, US-006, US-007, US-010, US-011, US-008, US-012]
  nfr: [NFR-008, NFR-019, NFR-020, NFR-027, NFR-029, NFR-040, NFR-048, NFR-051]
  adr: [ADR-007, ADR-004]
---
# SPEC-U02 — Thư viện: duyệt thư mục, thumbnail cache, chấm sao/cờ/nhãn, so sánh

> Thuật ngữ: Concept Clarity §2 (**Sidecar** là nguồn sự thật; cache chỉ là cache — ADR-007), `06_DATA_MODEL_FORMATS §6` (SQLite `index.db`), `01_UX_PRINCIPLES_IA` (§3 module Thư viện, §5.2 wireframe, §6 phím tắt), user guide `vi/02-thu-vien-va-chon-anh.md`. Hiến chương Điều 1.1, 1.4, 2.1–2.2, 3.4, 12.1. Phụ thuộc: SPEC-P01 (`embedded_preview`, `ImageMeta`, `fast_hash`), SPEC-P13 (`SidecarStore::update_meta`, di chuyển/xóa sidecar cùng ảnh), SPEC-P11 (half-size render cho thumbnail dự phòng, prefetch), SPEC-U01 (shell, phím tắt), SPEC-F04/F05. Quyết định áp dụng: DEC-016 (open_file mmap cho thumbnail), DEC-018 (tiến trình con `literaw-decoder`), DEC-022 (6 hãng + DNG), DEC-024 (thông lượng thumbnail), DEC-030 (`job://*`).

## 1. Bối cảnh & mục tiêu
Photographer cưới/kỷ yếu (P2, P3) mở thư mục 1.000–2.000 ảnh ngay sau buổi chụp và **cull** bằng bàn phím; không muốn "import vào catalog" như Lightroom. Thư viện phải: (1) hiện thumbnail đầu tiên < 1 s, cuộn mượt hàng nghìn ảnh; (2) chấm sao/cờ/nhãn bằng một phím, lưu vào sidecar (đi theo ảnh); (3) lọc/sắp xếp tức thì; (4) xem lớn (loupe) và so sánh; (5) xóa/di chuyển an toàn kèm sidecar. Cache SQLite chỉ để tăng tốc — xóa đi không mất gì (FR-012, ADR-007).

## 2. Phạm vi
- Trong phạm vi:
  - Mở thư mục (hộp thoại, thư mục gần đây, kéo-thả qua U01 `lib_open_path`), cây thư mục con, quét không đệ quy mặc định (tùy chọn đệ quy).
  - `LibraryIndex` (crate `literaw-io`): `index.db` SQLite WAL, 1 luồng ghi, migration theo `PRAGMA user_version`; bảng `folders`, `images`, `thumbs`, `kv` (06 §6, bản tinh chỉnh ở `contracts/index.sql`).
  - `ThumbnailService`: ảnh nhúng (P01, trong tiến trình `literaw-decoder`) → dự phòng half-size render (P11) → placeholder; 2 cỡ 256/1024 px; ưu tiên theo viewport; cache LRU theo dung lượng.
  - Thumbnail "đã chỉnh": render lại từ pipeline khi sidecar có tham số khác mặc định (nền, ưu tiên thấp).
  - Lưới ảo hóa (TanStack Virtual), cỡ thumbnail 96–512 px, badge sao/cờ/nhãn/đã chỉnh/lỗi.
  - Sao 0–5, cờ chọn/loại/bỏ, 4 nhãn màu (6–9) bằng phím tắt cho 1 hoặc nhiều ảnh; ghi sidecar `meta` qua P13; hoàn tác thao tác thư viện trong phiên.
  - Đọc sao/nhãn từ `.xmp` (Adobe) hoặc XMP nhúng khi chưa có `meta` LiteRAW (chỉ đọc).
  - Lọc (sao, cờ, nhãn, đã chỉnh, loại tệp, ISO, máy ảnh) + sắp xếp (tên, ngày chụp, ngày sửa).
  - Loupe + filmstrip, ←/→ có prefetch; panel Thông tin (≥ 20 trường EXIF).
  - So sánh 2–4 ảnh (FR-016, Should/v1) sau feature flag `library-compare`.
  - Xóa vào Thùng rác kèm sidecar (+ `.bak`), hoàn tác trong phiên; đổi tên/di chuyển kèm sidecar.
  - Làm mới thủ công (F5) và kiểm thay đổi khi cửa sổ lấy lại focus; theo dõi thư mục tự động (FR-010, Could/v1) sau feature flag `library-watch`.
  - IPC `lib_*` (05_API_CONTRACTS §4 + bổ sung), giao thức `literaw://thumb/…`, event `lib://*`.
- **Ngoài phạm vi (Out of scope):**
  - Nhập từ thẻ nhớ (FR-005, v1), tìm kiếm/từ khóa/ghi chú (FR-019, FR-020, v1), lọc nhắm mắt/mờ AI (FR-017, v1), chế độ Khảo sát (N), bộ sưu tập ảo.
  - Ghi `.xmp` Adobe; xuất (P12); batch sync (U08); mở ảnh ở Develop (P11/U03 — thư viện chỉ gọi `dev_open_image`).
  - Zoom 1:1 từ RAW đầy đủ trong Thư viện (chỉ zoom ảnh nhúng; 1:1 thật ở Develop/U04).
  - Màn hình Cài đặt cache (U09) — spec này chỉ cung cấp API dung lượng/xóa.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U02-01 | Event | WHEN người dùng mở một thư mục, hệ thống SHALL liệt kê tệp được hỗ trợ (REQ-U02-02), cập nhật `folders`/`images` và trả trang đầu `ImageSummary` (≤ 200 mục) ≤ 300 ms với thư mục 1.000 tệp trên SSD; thumbnail đầu tiên SHALL hiển thị < 1 s kể từ khi chọn thư mục (lần đầu, chưa có cache). | FR-003, US-002, NFR-008 |
| REQ-U02-02 | Ubiquitous | Thư viện SHALL nhận các đuôi RAW của DEC-022 (RAF, ARW, SR2, CR2, CR3, NEF, NRW, RW2, ORF, DNG) và JPEG/TIFF/PNG (không phân biệt hoa thường); SHALL bỏ qua tệp ẩn/hệ thống, `*.literaw.json`, `*.xmp`, `*.bak`, tệp tạm `.~*`; định dạng thật SHALL được xác nhận bằng magic bytes khi tạo thumbnail (sai → badge lỗi). | DEC-022, FR-001, FR-002 |
| REQ-U02-03 | Ubiquitous | `imageId` SHALL = `"i"` + 32 hex của blake3(đường dẫn tuyệt đối chuẩn hóa: tách `\\?\`, ký tự ổ chữ hoa, phân tách `\`, giữ nguyên dạng Unicode của tên) — ổn định khi xóa/tạo lại `index.db`; đổi tên/di chuyển qua app SHALL cập nhật ánh xạ và phát `lib://changed`. | 05_API_CONTRACTS §1, FR-012 |
| REQ-U02-04 | Event | WHEN lưới cần thumbnail, `ThumbnailService` SHALL lập lịch theo ưu tiên: (1) ô đang hiển thị, (2) ±2 màn hình quanh viewport, (3) phần còn lại của thư mục; yêu cầu cũ ngoài vùng (1)–(2) khi cuộn SHALL bị hạ ưu tiên/hủy; WHEN đổi thư mục, mọi job của thư mục cũ SHALL bị hủy ≤ 200 ms. | FR-003, FR-011, BR-035 |
| REQ-U02-05 | Ubiquitous | Thumbnail SHALL lấy từ ảnh nhúng (P01 `embedded_preview`, chạy trong `literaw-decoder`, DEC-016/018), xoay theo orientation, thu nhỏ về cạnh dài 256 và 1024 px, mã hóa JPEG q85; IF không có ảnh nhúng hợp lệ THEN SHALL dùng half-size render (P11) ở ưu tiên thấp; IF cả hai thất bại THEN SHALL hiện placeholder theo định dạng + badge lỗi. | FR-006, FR-012, 06 §6, REQ-P01-05 |
| REQ-U02-06 | Ubiquitous | Thông lượng tạo thumbnail lần đầu (ảnh nhúng, SSD, Tier B) SHALL ≥ 50 ảnh/s; đọc từ cache SQLite SHALL ≥ 150 ảnh/s; decode RAW đầy đủ SHALL không được dùng cho thumbnail. | DEC-024, IMP-IO-005 |
| REQ-U02-07 | Ubiquitous | Cache thumbnail SHALL lưu trong `%LOCALAPPDATA%/LiteRAW/cache/index.db` (WAL, `synchronous=NORMAL`, 1 luồng ghi); khóa hợp lệ = `(image_id, size_px)` + `src_size` + `src_mtime` + `fast_hash` + `sidecar_hash`; khi `size`/`mtime` tệp đổi, thumbnail và metadata SHALL bị vô hiệu và tạo lại. | FR-012, 06 §6 |
| REQ-U02-08 | Unwanted | IF `index.db` hỏng, bị khóa bởi tiến trình khác, hoặc bị xóa THEN hệ thống SHALL đổi tên tệp hỏng thành `index.db.corrupt-<ts>`, tạo DB mới, quét lại thư mục đang mở và không mất sao/cờ/nhãn/chỉnh sửa (đọc lại từ sidecar); không crash. | FR-012, ADR-007, Constitution 12.1 |
| REQ-U02-09 | Ubiquitous | Tổng dung lượng cache thumbnail SHALL ≤ giới hạn đọc từ `settings.cache.thumbs_max_gb` (1–50, mặc định 2; U09 sở hữu khối `cache`, CHG-009); vượt giới hạn SHALL dọn LRU theo `last_access` ở nền tới ≤ 90 % giới hạn; `lib_cache_info` và `app_clear_cache{kind:'thumbs'}` SHALL trả/giải phóng dung lượng. | NFR-020, FR-177 |
| REQ-U02-10 | State | WHILE lưới hiển thị, hệ thống SHALL ảo hóa (chỉ DOM cho hàng thấy + đệm), cỡ thumbnail chỉnh 96–512 px; cuộn liên tục thư mục 5.000 ảnh SHALL ≥ 55 FPS (p95 frame time ≤ 18 ms) và RAM toàn app tăng < 150 MB so với trước khi mở thư mục; 10.000 ảnh SHALL ≥ 30 FPS. | FR-011, NFR-008, US-002 |
| REQ-U02-11 | Ubiquitous | Mỗi ô SHALL hiển thị badge sao, cờ, nhãn màu, "đã chỉnh" (sidecar có tham số khác mặc định), lỗi/không hỗ trợ; badge SHALL phân biệt bằng hình dạng/biểu tượng (không chỉ màu) và có `aria-label`. | FR-011, Constitution 11.1 |
| REQ-U02-12 | Event | WHEN người dùng nhấn `0`–`5`, `P`/`X`/`U`, `6`–`9` (hoặc control tương ứng) với 1..N ảnh đang chọn ở lưới, loupe hoặc filmstrip, hệ thống SHALL cập nhật UI ≤ 50 ms, cập nhật `images` trong DB, và ghi `meta.rating`/`meta.flag`/`meta.color_label` vào sidecar qua `SidecarStore::update_meta` (P13, không cần session) trong ≤ 2 s; thao tác SHALL không tạo entry History của Develop. | FR-013, US-006, REQ-P13-23 |
| REQ-U02-13 | Event | WHEN người dùng nhấn `Ctrl+Z`/`Ctrl+Y` trong Thư viện, hệ thống SHALL hoàn tác/làm lại thao tác thư viện gần nhất (sao/cờ/nhãn hàng loạt, xóa, đổi tên, di chuyển) từ ngăn xếp phiên (≥ 50 bước). | FR-018, US-010, REQ-U01-13 |
| REQ-U02-14 | Event | WHEN quét ảnh chưa có `meta` trong `.literaw.json`, hệ thống SHALL đọc `xmp:Rating` và `xmp:Label` từ `<tên>.xmp` cùng thư mục hoặc XMP nhúng (quick-xml), ánh xạ sang sao/nhãn để hiển thị và lọc; hệ thống SHALL không ghi `.xmp`; sidecar LiteRAW được tạo khi người dùng đổi sao/cờ/nhãn lần đầu. | FR-013, TC-INT-IO-015 |
| REQ-U02-15 | Event | WHEN người dùng bật bộ lọc (sao ≥/=, cờ, tập nhãn, đã chỉnh, loại tệp RAW/JPEG/TIFF/PNG, khoảng ISO, máy ảnh) và sắp xếp (tên, ngày chụp, ngày sửa; tăng/giảm), kết quả SHALL đúng với tổ hợp ≥ 3 bộ lọc và trả ≤ 200 ms với 5.000 ảnh (truy vấn SQL có chỉ mục); bộ lọc SHALL được nhớ theo thư mục trong phiên. | FR-014, US-007 |
| REQ-U02-16 | Event | WHEN người dùng mở loupe (Enter/E/F/bấm đúp) hoặc dùng ←/→, hệ thống SHALL hiển thị ảnh kế tiếp ≤ 150 ms p95 (đã prefetch thumbnail 1024 + ảnh nhúng cỡ màn hình của 2 ảnh sau và 1 ảnh trước) và filmstrip SHALL đồng bộ vị trí; bấm đúp trong loupe/lưới với "Chỉnh sửa" SHALL gọi `dev_open_image`. | FR-015, US-006 |
| REQ-U02-17 | Event | WHEN người dùng mở panel Thông tin cho 1 ảnh, hệ thống SHALL hiển thị ≥ 20 trường `ImageMeta` (P01) định dạng theo locale (`Intl`, giờ địa phương hoặc offset); tọa độ GPS và số serial SHALL ẩn mặc định, chỉ hiện khi người dùng bấm "Hiện vị trí". | FR-007, US-011, NFR-048 |
| REQ-U02-18 | Optional | WHERE feature `library-compare` bật, hệ thống SHALL cho so sánh 2–4 ảnh đang chọn (phím `C`) cạnh nhau với zoom/pan đồng bộ (zoom tới 100 % ảnh nhúng), chọn ô đang focus bằng ←/→, và `P` gắn cờ chọn cho ô đang focus. | FR-016, US-008 |
| REQ-U02-19 | Event | WHEN người dùng xóa ảnh (phím Delete/menu) và xác nhận dialog `common.dialog.confirm_delete`, hệ thống SHALL chuyển ảnh, sidecar `.literaw.json` và `.literaw.json.bak` (nếu có) vào Thùng rác hệ thống trong một thao tác, cập nhật DB/lưới, và cho hoàn tác trong phiên (khôi phục từ Thùng rác); hệ thống SHALL không xóa vĩnh viễn. | FR-018, US-010, Constitution 2.2, REQ-P13-23 |
| REQ-U02-20 | Event | WHEN người dùng đổi tên hoặc di chuyển ảnh qua app, hệ thống SHALL đổi tên/di chuyển sidecar đi kèm (giữ tên `<tên mới kèm đuôi>.literaw.json`) và từ chối (lỗi `E_INVALID_ARG{reason:'exists'}`) nếu đích đã tồn tại tệp cùng tên — không ghi đè. | FR-018, Constitution 2.2 |
| REQ-U02-21 | Unwanted | IF tệp hỏng/không hỗ trợ/làm crash `literaw-decoder` THEN ô SHALL hiện badge lỗi với tooltip `common.error.<code>` (DEC-011), quét/thumbnail các tệp khác SHALL tiếp tục, tiến trình decoder SHALL được khởi động lại và tệp gây crash được đánh dấu để không thử lại tự động trong phiên. | FR-009, NFR-040, DEC-018 |
| REQ-U02-22 | Unwanted | IF thư mục nằm trên ổ mạng/USB bị ngắt hoặc không còn quyền đọc THEN lưới SHALL giữ thumbnail đã cache, đánh dấu thư mục "ngoại tuyến", các thao tác ghi bị vô hiệu kèm `disabledReasonKey`, và UI SHALL không treo (mọi I/O ở io-pool có timeout 5 s/tệp). | NFR-027, TC-INT-IO-004 |
| REQ-U02-23 | Event | WHEN người dùng nhấn F5 hoặc cửa sổ lấy lại focus sau ≥ 2 s, hệ thống SHALL so sánh danh sách tệp/mtime với DB và cập nhật lưới (thêm/xóa/đổi) ≤ 1 s cho 1.000 tệp. | FR-010, TC-INT-IO-006 |
| REQ-U02-24 | Optional | WHERE feature `library-watch` bật, hệ thống SHALL theo dõi thư mục đang mở và hiển thị tệp mới/xóa/đổi tên trong lưới < 3 s, gộp sự kiện dồn dập (debounce 500 ms). | FR-010, US-012 |
| REQ-U02-25 | Event | WHEN sidecar của ảnh có tham số khác mặc định (sau khi đóng session Develop, sau sync U08, hoặc khi quét thấy `sidecar_hash` mới), hệ thống SHALL xếp lịch render thumbnail "đã chỉnh" (P11, mức L4/1024 px) ở ưu tiên thấp nhất và thay ảnh nhúng khi xong; tối đa 1 render đồng thời, nhường khi người dùng đang thao tác Develop. | FR-011, FR-012 |
| REQ-U02-26 | Ubiquitous | Đường dẫn tuyệt đối chỉ SHALL lưu trong `index.db` cục bộ; log, telemetry, gói chẩn đoán và payload event SHALL không chứa đường dẫn hay tên tệp (chỉ `imageId`/`folderId`); `lib_pick_folder`/`lib_list_folders` SHALL chỉ trả đường dẫn cho UI. | Constitution 1.4, NFR-048, DEC-025 |
| REQ-U02-27 | Ubiquitous | Thư viện SHALL hỗ trợ đường dẫn Unicode (NFC/NFD), > 260 ký tự, UNC, ổ USB; tên hiển thị SHALL chuẩn hóa NFC khi so sánh/sắp xếp nhưng giữ nguyên byte khi truy cập tệp. | NFR-027, TC-INT-IO-005 |
| REQ-U02-28 | Ubiquitous | Mở/đóng 500 thư mục liên tiếp SHALL không làm RAM tăng > 5 %; mọi job quét/thumbnail SHALL chạy ngoài luồng UI (io-pool 4 luồng + pool decoder 1–2 tiến trình) và hủy được. | NFR-019, Constitution 3.4, BR-035 |
| REQ-U02-29 | Ubiquitous | Mọi control Thư viện SHALL có `ToolKey` 4 trường và hoạt động bằng bàn phím (lưới: mũi tên, Home/End, PgUp/PgDn, Shift/Ctrl chọn nhiều, Space chọn); phím tắt đăng ký qua `ShortcutRegistry` (U01). | Constitution 6.1, NFR-051, FR-164 |
| REQ-U02-30 | Event | WHEN người dùng gỡ một thư mục khỏi thư viện, hệ thống SHALL gọi `face_data_delete{folderId}` (U08) để xóa embedding/ảnh cắt/nhãn nhóm người/đồng ý của thư mục đó; việc chọn nhiều ảnh và chọn ảnh chủ (REQ-U08-11) SHALL dùng lưới U02 (không có lưới riêng). | CHG-008, REQ-U08-15, REQ-U08-11 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U02-01** (REQ-U02-01, -02) — Given thư mục 1.000 tệp (800 ARW, 100 RAF, 50 JPEG, 50 `.literaw.json`/`.xmp`/`desktop.ini`), cache trống, SSD, When mở, Then `lib_list_images` trang đầu ≤ 300 ms, đúng 950 ảnh (không có sidecar/xmp/tệp ẩn), thumbnail đầu tiên hiển thị < 1 s (p95 trên 10 lần).
  - Kiểm chứng: TC-PERF-LIB-001, TC-UNIT-LIB-001
- **AC-U02-02** (REQ-U02-03) — Given ảnh `D:\Ảnh cưới\IMG 1.RAF`, When tính `imageId` trước và sau khi xóa `index.db`, và với tiền tố `\\?\`, Then cùng giá trị; đổi tên qua app → `imageId` mới, `lib://changed` phát, sao/cờ giữ nguyên.
  - Kiểm chứng: TC-UNIT-LIB-002
- **AC-U02-03** (REQ-U02-04) — Given thư mục 2.000 ảnh và hàng đợi đã có 1.500 job, When cuộn tới cuối trong 1 s, Then job cho ô đang thấy được chạy trước job cũ (đo thứ tự hoàn thành), và When đổi thư mục, Then không còn job thư mục cũ chạy sau 200 ms.
  - Kiểm chứng: TC-UNIT-LIB-003, TC-INT-LIB-001
- **AC-U02-04** (REQ-U02-05, -06) — Given bộ 200 tệp 24MP của 7 nhóm định dạng (DEC-022), When tạo thumbnail lần đầu (Tier B, SSD), Then ≥ 50 ảnh/s, orientation đúng 100 % (so ảnh tham chiếu), 0 lần gọi decode RAW đầy đủ (đếm span `decode`); Given đọc lại từ cache, Then ≥ 150 ảnh/s; tệp không ảnh nhúng → thumbnail half-size; tệp hỏng → placeholder + badge.
  - Kiểm chứng: TC-PERF-LIB-002, TC-INT-LIB-002
- **AC-U02-05** (REQ-U02-07) — Given thumbnail đã cache, When ghi đè tệp gốc bằng ảnh khác cùng tên (đổi size + mtime), Then lần hiển thị sau thumbnail và metadata được tạo lại; chỉ đổi `sidecar_hash` → chỉ thumbnail "đã chỉnh" được tạo lại.
  - Kiểm chứng: TC-UNIT-IO-001, TC-UNIT-LIB-004
- **AC-U02-06** (REQ-U02-08) — Given `index.db` bị ghi rác 4 KB giữa tệp, When mở app và thư mục, Then có `index.db.corrupt-<ts>`, DB mới được tạo, sao/cờ/nhãn hiển thị đúng như sidecar, không crash; xóa `index.db` khi app tắt → cùng kết quả.
  - Kiểm chứng: TC-INT-IO-008, TC-INT-LIB-003
- **AC-U02-07** (REQ-U02-09) — Given giới hạn 100 MB (test) và 3.000 thumbnail 1024 px, When vượt giới hạn, Then dung lượng về ≤ 90 MB, thumbnail truy cập gần nhất còn; `app_clear_cache{kind:'thumbs'}` trả `freedBytes` > 0 và không đụng sidecar (hash sidecar trước/sau giống).
  - Kiểm chứng: TC-UNIT-LIB-005
- **AC-U02-08** (REQ-U02-10, -11) — Given thư mục 5.000 ảnh đã cache, When cuộn tự động hết lưới ở cỡ 160 px (Tier B, 1920×1080), Then frame time p95 ≤ 18 ms (≥ 55 FPS), RAM toàn app tăng < 150 MB; 10.000 ảnh → ≥ 30 FPS; axe: mọi badge có `aria-label`, chế độ xám (grayscale filter) vẫn phân biệt được cờ chọn/loại.
  - Kiểm chứng: TC-PERF-LIB-003, TC-E2E-LIB-001
- **AC-U02-09** (REQ-U02-12) — Given 30 ảnh được chọn, When nhấn `4` rồi `P` rồi `7`, Then badge cập nhật ≤ 50 ms, DB cập nhật, 30 sidecar có `meta.rating:4, flag:'pick', color_label:'yellow'` sau ≤ 2 s, không có entry History; khởi động lại app → giữ nguyên.
  - Kiểm chứng: TC-INT-LIB-004, TC-E2E-LIB-002
- **AC-U02-10** (REQ-U02-13) — Given đã gắn sao 30 ảnh rồi xóa 2 ảnh, When `Ctrl+Z` 2 lần, Then 2 ảnh khôi phục từ Thùng rác (cả sidecar), rồi sao 30 ảnh về giá trị cũ; `Ctrl+Y` làm lại theo thứ tự.
  - Kiểm chứng: TC-UNIT-LIB-006, TC-E2E-LIB-003
- **AC-U02-11** (REQ-U02-14) — Given 20 ảnh có `.xmp` của Lightroom (rating 1–5, label "Red"/"Green") và 5 ảnh có cả `.literaw.json` meta khác, When quét, Then 20 ảnh hiển thị sao/nhãn từ XMP, 5 ảnh dùng meta LiteRAW; không tệp `.xmp` nào bị sửa (hash).
  - Kiểm chứng: TC-INT-IO-015
- **AC-U02-12** (REQ-U02-15) — Given 5.000 ảnh có dữ liệu ngẫu nhiên (seed cố định) và mô hình tham chiếu lọc trong bộ nhớ, When chạy 200 tổ hợp bộ lọc ngẫu nhiên (≥ 3 điều kiện) × 3 kiểu sắp xếp, Then kết quả bằng mô hình tham chiếu và p95 ≤ 200 ms.
  - Kiểm chứng: TC-UNIT-LIB-007, TC-PERF-LIB-004
- **AC-U02-13** (REQ-U02-16) — Given loupe ở ảnh 10 của thư mục 300 ARW, When nhấn → 50 lần cách nhau 300 ms, Then thời gian từ phím tới ảnh hiển thị p95 ≤ 150 ms, filmstrip luôn đánh dấu đúng ảnh; bấm đúp → Develop mở đúng `imageId`.
  - Kiểm chứng: TC-PERF-LIB-005, TC-E2E-LIB-004
- **AC-U02-14** (REQ-U02-17) — Given ảnh có GPS + serial, When mở panel Thông tin ở vi và en, Then ≥ 20 trường có giá trị đúng (so `ImageMeta`), ngày giờ dạng `dd/MM/yyyy HH:mm` (vi) / `MM/dd/yyyy` (en), GPS/serial không có trong DOM cho tới khi bấm "Hiện vị trí".
  - Kiểm chứng: TC-UNIT-LIB-008
- **AC-U02-15** (REQ-U02-18) — Given flag `library-compare` bật và 3 ảnh được chọn, When nhấn `C`, zoom 100 % và pan ô 1, Then 3 ô zoom/pan đồng bộ (lệch tâm ≤ 1 px CSS), `P` gắn cờ chọn cho ô đang focus; flag tắt → phím `C` không làm gì.
  - Kiểm chứng: TC-E2E-LIB-005
- **AC-U02-16** (REQ-U02-19, -20) — Given ảnh có sidecar và `.bak`, When xóa và xác nhận, Then 3 tệp nằm trong Thùng rác (Windows: `IShellItem` trong Recycle Bin), lưới bỏ ảnh; Given đổi tên `IMG_1.RAF` → `Cuoi_001.RAF`, Then sidecar thành `Cuoi_001.RAF.literaw.json`; đổi tên trùng tệp có sẵn → `E_INVALID_ARG{reason:'exists'}`, không tệp nào bị ghi đè (hash).
  - Kiểm chứng: TC-INT-LIB-005, TC-INT-IO-003
- **AC-U02-17** (REQ-U02-21) — Given thư mục có 3 tệp hỏng (cắt cụt, 0 byte, JPEG đổi đuôi `.NEF`) và 1 tệp fuzz làm decoder crash (fixture), When quét, Then 4 ô có badge lỗi đúng mã, 96 ảnh còn lại có thumbnail, tiến trình app không crash, decoder được khởi động lại 1 lần, tệp crash không bị thử lại.
  - Kiểm chứng: TC-INT-LIB-006
- **AC-U02-18** (REQ-U02-22) — Given thư mục trên share SMB đã cache, When ngắt mạng và cuộn/chấm sao, Then lưới hiển thị thumbnail cache, banner "ngoại tuyến", chấm sao bị vô hiệu có tooltip lý do, UI phản hồi (không frame > 100 ms do I/O).
  - Kiểm chứng: TC-INT-IO-004, TC-E2E-LIB-006
- **AC-U02-19** (REQ-U02-23, -24) — Given thư mục đang mở, When copy 20 tệp vào và xóa 5 tệp bằng Explorer rồi nhấn F5, Then lưới cập nhật ≤ 1 s; With `library-watch` bật, Then cập nhật < 3 s không cần F5.
  - Kiểm chứng: TC-INT-IO-006, TC-INT-LIB-007
- **AC-U02-20** (REQ-U02-25) — Given ảnh có sidecar với `exposure.ev: +1`, When đóng session Develop, Then trong ≤ 10 s (idle) thumbnail của ảnh là bản render đã chỉnh (độ sáng trung bình cao hơn bản nhúng), badge "đã chỉnh" hiện; khi người dùng đang kéo slider ở Develop, không có render thumbnail chạy song song (đếm span).
  - Kiểm chứng: TC-INT-LIB-008
- **AC-U02-21** (REQ-U02-26) — Given quét thư mục `C:\Users\Hạnh\Ảnh\Khách VIP` có ảnh lỗi, When thu log + gói chẩn đoán + bắt mọi payload event `lib://*`, Then 0 lần xuất hiện `Hạnh`, `Khách VIP`, `C:\Users`, tên tệp; chỉ có `imageId`/`folderId`.
  - Kiểm chứng: TC-INT-LIB-009
- **AC-U02-22** (REQ-U02-27) — Given thư mục NFD `Chị Hạnh` với đường dẫn > 260 ký tự và UNC `\\nas\ảnh\`, When mở, chấm sao, đổi tên, xóa, Then mọi thao tác thành công và sidecar đúng cạnh ảnh.
  - Kiểm chứng: TC-INT-IO-005, TC-E2E-018
- **AC-U02-23** (REQ-U02-28) — Given soak 500 lần mở/đóng 5 thư mục (200–2.000 ảnh), When đo working set, Then tăng < 5 % so với lần 10; luồng UI không có task > 50 ms do thư viện (Long Tasks API).
  - Kiểm chứng: TC-PERF-LIB-006
- **AC-U02-24** (REQ-U02-29) — Given chỉ dùng bàn phím, When chọn 10 ảnh bằng Shift+mũi tên, chấm 5 sao, lọc 5 sao, mở loupe, Then thành công không dùng chuột; `require-help-key` + `i18n-check` xanh cho `ui/src/lib/library/**`.
  - Kiểm chứng: TC-E2E-013, TC-E2E-LIB-007
- **AC-U02-25** (REQ-U02-30) — Given thư mục đã có dữ liệu nhóm người (`faces.db`, cờ `batch-face-group` bật), When gỡ thư mục khỏi thư viện, Then `face_data_delete{folderId}` được gọi và `faces.db` không còn bản ghi của thư mục đó; thumbnail/sidecar/ảnh gốc không bị đụng; cờ tắt → không gọi (không tạo `faces.db`).
  - Kiểm chứng: TC-INT-BAT (U08, `face_data_delete`), TC-INT-LIB-010 (đề xuất)

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Mở thư mục 1.000 tệp → trang đầu | ≤ 300 ms | integration (SSD) | TC-PERF-LIB-001 |
| Thumbnail đầu tiên | < 1 s (FR-003) | E2E trace | TC-PERF-LIB-001 |
| Thumbnail lần đầu (ảnh nhúng) | ≥ 50 ảnh/s (DEC-024) | criterion + integration | TC-PERF-LIB-002 |
| Thumbnail từ cache | ≥ 150 ảnh/s (DEC-024) | criterion | TC-PERF-LIB-002 |
| Cuộn 5.000 / 10.000 ảnh | ≥ 55 / ≥ 30 FPS | Playwright trace | TC-PERF-LIB-003 |
| RAM thêm khi mở 5.000 ảnh | < 150 MB (FR-011, US-002) | Performance Counter | TC-PERF-LIB-003 |
| Lọc + sắp xếp 5.000 ảnh | ≤ 200 ms p95 (FR-014) | integration | TC-PERF-LIB-004 |
| Loupe ảnh kế tiếp | ≤ 150 ms p95 (FR-015) | E2E | TC-PERF-LIB-005 |
| Ghi sao/cờ/nhãn vào sidecar | ≤ 2 s (P13 autosave) | integration | TC-INT-LIB-004 |
| Soak 500 lần mở/đóng | RAM +< 5 % (NFR-019) | soak | TC-PERF-LIB-006 |
| Kích thước cache trung bình | ≈ 20 KB (256) + 120 KB (1024)/ảnh | đo | TC-UNIT-LIB-005 |
| Độ chính xác màu | Thumbnail nhúng: không áp dụng; thumbnail "đã chỉnh" theo P11/P12 (cùng pipeline) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Tool-leaf có sẵn: `library.rating.stars`, `library.flag.pick`, `library.label.color`, `library.compare.survey`, `library.filter.bar`, `library.import.copy` (ẩn tới v1, FR-005).
- Tool-leaf mới (4 trường): `library.folder.{open,tree,recent,recursive}`, `library.grid.{thumb_size,sort,select_all}`, `library.view.{grid,loupe,info,filmstrip}`, `library.filter.{rating,flag,label,edited,file_type,iso,camera,clear}`, `library.file.{delete,rename,move,refresh,reveal}`, `library.info.show_location`.
- Chuỗi thường mới: `library.status.{scanning,offline,thumb_error,unsupported,edited,scan_count}` (ICU plural), `library.sort.{name,capture_time,modified_time,asc,desc}`, `library.label.{red,yellow,green,blue}`, `library.flag.{picked,rejected,none}`, `library.info.field.*` (≥ 20 nhãn trường EXIF), `library.undo.{rating,flag,label,delete,rename,move}`; dùng lại `common.empty.library.*`, `common.dialog.confirm_delete.*`.
- Hướng dẫn: `02-thu-vien-va-chon-anh#thu-vien`, `02-thu-vien-va-chon-anh#chon-anh-nhanh`, `02-thu-vien-va-chon-anh#nhap-anh` (cho nút Nhập ảnh v1), `11-phim-tat#bang-phim-tat`.
- A11y: lưới `role="grid"` với `aria-rowcount`/`aria-colindex`, ô `gridcell` `aria-selected`; badge có biểu tượng + `aria-label`; loupe có nút Trước/Sau; không bắt phím một-phím khi focus trong ô nhập (U01 REQ-U01-11).
- Văn phong: xóa → "Ảnh sẽ được chuyển vào Thùng rác. Bạn có thể khôi phục." (đã có).

## 7. Dữ liệu & hợp đồng
- `contracts/index.sql` — schema `index.db` v1 (tinh chỉnh từ 06 §6: thêm `src_size`, `src_mtime`, `sidecar_hash`, `edited`, `xmp_rating`, `xmp_label`, `error_code`, `bytes`; bỏ `blur_score`/`eyes_closed` khỏi v1 — thuộc FR-017 v1).
- `contracts/library_ipc.rs` — kiểu command/event `lib_*` (tauri-specta, F04), `ImageSummary`, `LibFilter`, `LibSort`, `ThumbSize`, `LibraryUndo`.
- `contracts/thumb-protocol.md` — `literaw://thumb/{imageId}/{size}?v=<etag>`, ETag, mã lỗi, cache header, hàng đợi ưu tiên.
- IPC (05_API_CONTRACTS §4, bổ sung đánh dấu "mới"): `lib_pick_folder`, `lib_open_path` (mới, dùng bởi U01), `lib_list_folders`, `lib_scan_folder`, `lib_list_images`, `lib_get_summary` (mới), `lib_get_thumbnail`, `lib_set_viewport` (mới — ưu tiên thumbnail), `lib_prefetch` (mới), `lib_get_metadata`, `lib_set_rating`, `lib_set_flag`, `lib_set_label`, `lib_delete_images`, `lib_restore_deleted` (mới), `lib_rename_image` (mới), `lib_move_images` (mới), `lib_refresh` (mới), `lib_cache_info` (mới), `lib_undo`/`lib_redo` (mới); event `lib://scan-progress`, `lib://changed`, `lib://thumb-ready`, `job://*`.
- Sidecar: chỉ `meta` qua P13 `update_meta`; rating 0–5 + `flag` riêng (CHG-004, DEC-155).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P01 (ảnh nhúng ≤ 120 ms p95/tệp, `ImageMeta`, `fast_hash`), DEC-018 tiến trình `literaw-decoder` (ADR-014 (đề xuất) chưa có), P13 (`update_meta`, đổi tên/xóa sidecar), P11 (half-size, render thumbnail đã chỉnh, prefetch), U01 (shell, phím tắt, undo routing), F04 (IPC), BOM #12 (TanStack Virtual), #16 (rusqlite, quick-xml).
- Rủi ro: tệp không có ảnh nhúng đủ lớn (vd. một số DNG điện thoại) làm thông lượng tụt do half-size render → đo riêng trong TC-PERF-LIB-002, ưu tiên thấp.
- Rủi ro: Recycle Bin trên ổ mạng không tồn tại (Windows xóa vĩnh viễn) → phải hỏi lại bằng dialog riêng (Q-U02-06).
- Rủi ro: antivirus/OneDrive làm chậm đọc 64 KB đầu/cuối (fast_hash) → dùng `src_size + src_mtime` làm khóa nhanh, `fast_hash` tính nền.
- Rủi ro: WebView2 giải mã nhiều `<img>` 1024 px tốn RAM → lưới chỉ dùng 256 px khi ô ≤ 256 px CSS×DPR; 1024 cho loupe/ô lớn.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-U02-01 — **Đã đóng bởi CHG-009 (chờ PM xác nhận Q-U09-05):** giới hạn thumbnail = `cache.thumbs_max_gb` 1–50 (mặc định 2), hai giới hạn cache riêng (thumb/AI) thỏa NFR-020 theo từng loại. Giới hạn cache mặc định: NFR-020 "≤ 5 GB, đặt được 1–50 GB" vs `06_DATA_MODEL §6` "dọn LRU khi cache > 2 GB" và `§7` `cache_max_gb: 2`. Spec đề xuất **2 GB mặc định** (thỏa "≤ 5 GB"), khoảng 1–50 GB; đề xuất DEC. — Tech Lead + PM — S2
- [x] Q-U02-02 — Thư viện Rust cho Thùng rác (có khôi phục để hoàn tác — FR-018) và theo dõi thư mục (FR-010) **chưa có trong BOM §16**: đề xuất thêm `trash` (MIT) và `notify` (CC0/MIT/Apache) qua DEC + `cargo deny`; phương án thay thế: tự gọi `IFileOperation` qua crate `windows` (không có khôi phục dễ dàng). — Tech Lead + Legal — S2 → **Chốt 2026-12-17:** Thêm `trash` (MIT) và `notify` (CC0/MIT/Apache) vào BOM §16 qua DEC + `cargo deny` (follow-up).
- [x] Q-U02-03 — Đã đóng bởi CHG-004 / DEC-155: P13 REQ-P13-23 `rating` 0..5 + `flag` (`pick|reject`) riêng; −1 cũ migrate thành `rating 0` + `flag reject` (REQ-P13-35). Ghi chú gốc: Biểu diễn sao/cờ: SPEC-P13 REQ-P13-23 ghi `rating −1..5` (kiểu Lightroom: −1 = loại) trong khi 05_API_CONTRACTS dùng `rating 0..5` + `flag` riêng. Spec dùng **0..5 + flag**; cần CHG cho P13 (hoặc làm rõ −1 chỉ để đọc XMP). — Tech Lead — S2
- [x] Q-U02-04 — Định nghĩa `imageId` (05_API: "từ `images.id` hoặc blake3 path") — spec chốt blake3(path chuẩn hóa) (REQ-U02-03); cập nhật 05_API_CONTRACTS. — Tech Lead — S2 → **Chốt 2026-12-17:** imageId = blake3(path chuẩn hóa) (REQ-U02-03); 05_API_CONTRACTS cập nhật (follow-up).
- [x] Q-U02-05 — Ngân sách thumbnail: IMP-IO-005 "1.000 thumb ≤ 40 s" (25/s) vs DEC-024 (≥ 50/s); PERF-10 (≥ 150/s ảnh nhúng) vs DEC-024 (150/s từ cache). Spec theo DEC-024; đề nghị sửa IMP-IO-005 và PERF-10. — QA + Tech Lead — S2 → **Chốt 2026-12-17:** Theo DEC-024 (≥ 50 thumb/s; 150/s từ cache); IMP-IO-005 và PERF-10 sửa theo (follow-up).
- [x] Q-U02-06 — Xóa trên ổ mạng/USB không có Thùng rác: chặn, hay hỏi xác nhận "xóa vĩnh viễn" (trái tinh thần Constitution 2.2)? Spec đề xuất **chặn mặc định** + hướng dẫn xóa bằng Explorer. — PM + UX — S2 → **Chốt 2026-12-17:** Chặn xóa mặc định trên ổ mạng/USB không có Thùng rác + hướng dẫn xóa bằng Explorer (theo Constitution 2.2).
- [x] Q-U02-07 — FR-016 (So sánh) là S/v1 nhưng spec map đặt trong U02 (S2–S3): spec để sau feature flag; PM xác nhận có vào MVP hay không. — PM — S2 → **Chốt 2026-12-17:** So sánh (FR-016) để sau feature flag, không thuộc MVP; PM đã duyệt trì hoãn sang v1.
- [x] Q-U02-08 — Thumbnail "đã chỉnh" (REQ-U02-25): chi phí render nền sau sync 200 ảnh (U08) có thể ≈ 200 × 0,3–1 s; có chấp nhận hiển thị ảnh nhúng + badge cho tới khi render xong không? — UX + Tech Lead — S3 → **Chốt 2026-12-17:** Chấp nhận hiển thị ảnh nhúng + badge "đang cập nhật" cho tới khi render nền xong (hàng đợi ưu tiên thấp); đo chi phí sau sync 200 ảnh thành mục xác minh V-U02-Q08.
- [x] Q-U02-09 — Phím Thư viện trong guide 02 (`F` toàn màn hình, `C` so sánh, `N` khảo sát) chưa có trong 01_UX §6; `N` (Khảo sát) ngoài phạm vi 1.0. — UX — S2 → **Chốt 2026-12-17:** Giữ `F` và `C` (thêm vào 01_UX §6, follow-up); `N` (Khảo sát) ngoài phạm vi 1.0, bỏ khỏi guide 02.
- [x] Q-U02-10 — Ánh xạ nhãn màu: 4 phím 6–9 (01_UX §6, FR-013 "5 nhãn màu"): nhãn thứ 5 (tím) không có phím mặc định — chỉ chọn qua menu? — UX + BA — S2 → **Chốt 2026-12-17:** Nhãn tím chỉ chọn qua menu/bảng nhãn, không có phím mặc định (phím 6–9 cho 4 nhãn); 01_UX §6 ghi rõ.
- [x] Q-U02-11 — DEC-018 yêu cầu ADR-014 (đề xuất) cho tiến trình `literaw-decoder`; U02 phụ thuộc pool decoder cho thumbnail — cần ADR trước khi U02 Approved. — Tech Lead — S2 → **Chốt 2026-12-17:** Chốt: tiến trình `literaw-decoder` riêng (DEC-018) làm pool decoder cho thumbnail, cách ly crash/RAM; U02 gọi qua IPC. Follow-up: tạo ADR-014 (Accepted) với quyết định này.
