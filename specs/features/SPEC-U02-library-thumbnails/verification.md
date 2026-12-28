---
id: VER-U02
spec: SPEC-U02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U02

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-U02-01 | REQ-U02-01, -02 | TC-PERF-LIB-001, TC-UNIT-LIB-001 | Một phần: TC-UNIT-LIB-001 đạt (lọc đuôi/ẩn); thuộc tính ẩn/hệ thống Windows chạy trên CI; TC-PERF-LIB-001 chưa chạy | `cargo test -p literaw-io --test library_scan` (8/8, ext4/WSL2) |
| AC-U02-02 | REQ-U02-03 | TC-UNIT-LIB-002 | Một phần: TC-UNIT-LIB-002 đạt (`imageId` ổn định với `\\?\`, tạo lại DB); đổi tên qua app chưa làm | `cargo test -p literaw-io --test library_scan` |
| AC-U02-03 | REQ-U02-04 | TC-UNIT-LIB-003, TC-INT-LIB-001 | Một phần: TC-UNIT-LIB-003 (4 mức ưu tiên, dedupe `(imageId, size)`, nâng ưu tiên viewport, hủy thư mục) và TC-INT-LIB-001 (cuộn nhanh 2.000 ảnh + đổi thư mục hủy ≤ 200 ms) đạt ở tầng `ThumbnailService`; T-U02-07: 500 request `literaw://thumb` đồng thời được trả placeholder và được tạo trước hàng đợi nền (`cargo test -p literaw-app --test thumb_protocol`, 5/5); chưa thử trong cửa sổ WebView2 thật | `cargo test -p literaw-app --test thumbs` (ext4/WSL2) |
| AC-U02-04 | REQ-U02-05, -06 | TC-PERF-LIB-002, TC-INT-LIB-002 | Một phần: TC-INT-LIB-002 đạt với DNG tổng hợp (orientation 1/3/6/8 + portrait + không ảnh nhúng → fallback `halfsize`), JPEG (orientation 1–8), TIFF (1/6), PNG, không EXIF, không gọi decode RAW đầy đủ; TC-PERF-LIB-002 đạt 60,8 ảnh/s lần đầu & >36.000 ảnh/s từ cache trên WSL2 (ext4, 2 tiến trình decoder). Bộ 200 tệp RAW 7 hãng thật (BLK-002) và máy Tier B Windows chưa chạy | `cargo test -p literaw-app --test thumbs`; `cargo test -p literaw-app --test thumbs --features decoder-inproc`; `cargo bench -p literaw-app --bench thumbs` |
| AC-U02-05 | REQ-U02-07 | TC-UNIT-IO-001, TC-UNIT-LIB-004 | Các TC đạt: ghi đè tệp và quét lại tạo khóa thumbnail mới, đổi hash sidecar chỉ làm hết hạn thumbnail đã chỉnh; bộ đếm đúng khi ghi đè và khi xóa ảnh theo cascade. Chưa kiểm tra thay đổi chỉ ở `fast_hash` | `cargo test -p literaw-io --test thumb_cache` (5/5) |
| AC-U02-06 | REQ-U02-08 | TC-INT-IO-008, TC-INT-LIB-003 | Một phần: tầng DB đạt (9/9, ext4/WSL2); quét lại + sao/cờ/nhãn từ sidecar chờ T-U02-03; NTFS chưa đo | `cargo test -p literaw-io --test library_db` |
| AC-U02-07 | REQ-U02-09 | TC-UNIT-LIB-005 | TC đạt: 3.000 thumbnail vượt 100 MiB, LRU nền giảm xuống ≤ 90 MiB và giữ mục truy cập gần nhất. Hàm xóa trả số byte và giữ nguyên hash sidecar. Nối lệnh `app_clear_cache` ở T-U09-08, nối giới hạn từ cài đặt ở T-U02-CHG8-01 | `cargo test -p literaw-io --test thumb_cache` (5/5) |
| AC-U02-08 | REQ-U02-10, -11 | TC-PERF-LIB-003, TC-E2E-LIB-001 | Một phần: mức component đạt (badge có `aria-label`, hình khác nhau, axe 0 lỗi serious/critical, 10.000 ảnh chỉ dựng ô nhìn thấy); FPS/RAM (TC-PERF-LIB-003, Windows Tier B) và Playwright chưa chạy | `pnpm -C ui exec vitest run --configLoader runner tests/library` (jsdom/WSL2) |
| AC-U02-09 | REQ-U02-12 | TC-INT-LIB-004, TC-E2E-LIB-002 | Một phần: TC-INT-LIB-004 đạt; TC-E2E-LIB-002 mức component đạt (30 ảnh, `4`/`P`/`7` gọi đúng lệnh); đo ≤ 50 ms và khởi động lại app chưa chạy | `cargo test -p literaw-app --test meta_ops`; `pnpm -C ui exec vitest run --configLoader runner tests/library` (jsdom/WSL2) |
| AC-U02-10 | REQ-U02-13 | TC-UNIT-LIB-006, TC-E2E-LIB-003 | Một phần: TC-UNIT-LIB-006 đạt (7/7: proptest + stack 50 bước + xóa redo; `lib_undo`/`lib_redo` qua IPC với thao tác giả: thứ tự, ngăn xếp rỗng → `op: null`, thao tác mới xóa redo, undo/redo lỗi không làm hỏng ngăn xếp; ext4/WSL2). Chưa có lệnh thư viện nào đẩy vào ngăn xếp: sao/cờ/nhãn (T-U02-08 còn Todo), xóa/đổi tên/di chuyển (mới có lõi `fsops`, chưa có command). Thùng rác thật và TC-E2E-LIB-003 chưa làm | `cargo test -p literaw-app --test lib_undo` |
| AC-U02-11 | REQ-U02-14 | TC-INT-IO-015 | Một phần: TC-INT-IO-015 đạt (7/7 test: sidecar, XMP nhúng, nhãn/sao sai, DOCTYPE, không ghi); chưa nối vào quét/hiển thị | `cargo test -p literaw-io --test xmp_meta` |
| AC-U02-12 | REQ-U02-15 | TC-UNIT-LIB-007, TC-PERF-LIB-004 | Một phần: TC-UNIT-LIB-007 đạt (240 tổ hợp proptest lọc/sắp xếp/phân trang khớp mô hình tham chiếu + JSON `flag: null` + chống SQL injection + 3 test `FilterBar` gồm nhớ bộ lọc theo thư mục và axe 0 lỗi); TC-PERF-LIB-004 đạt trên WSL2 (5.000 ảnh × 200 tổ hợp ≥ 3 điều kiện × 3 kiểu sắp xếp: p50 = 1,13 ms, p95 = 1,70 ms ≤ 200 ms); Tier B Windows chưa đo | `cargo test -p literaw-io --test filter_prop`; `cargo test -p literaw-app --test lib_ipc`; `pnpm -C ui exec vitest run --configLoader runner tests/library/filterBar.test.ts` |
| AC-U02-13 | REQ-U02-16 | TC-PERF-LIB-005, TC-E2E-LIB-004 | Một phần: loupe, filmstrip, `lib_prefetch` (+2/−1) và bộ đệm LRU đạt ở mức component/unit; chưa đo p95 ≤ 150 ms, chưa chạy E2E Playwright, bấm đúp → Develop chờ lệnh `dev_open_image` (chưa có) | `pnpm -C ui exec vitest run --configLoader runner tests/library`; `cargo test -p literaw-app --lib prefetch` (WSL2) |
| AC-U02-14 | REQ-U02-17 | TC-UNIT-LIB-008 | TC đạt: định dạng vi/en, ≥ 20 trường, GPS/serial không có trong DOM tới khi bấm "Hiện vị trí". JPEG/TIFF/PNG mới có trường tệp (chưa đọc EXIF) | `pnpm -C ui exec vitest run --configLoader runner tests/library` (14/14); `cargo test -p literaw-app --lib prefetch` (2/2) |
| AC-U02-15 | REQ-U02-18 | TC-E2E-LIB-005 | Một phần: mức component đạt (3 ô zoom/pan đồng bộ, `P` chỉ gắn cờ ô focus, 1 hoặc 5 ảnh và cờ tắt → `C` không làm gì); Playwright `ui/e2e/library/compare.spec.ts` đã viết, chưa chạy; 100 % tính theo ảnh xem trước 2560 px | `pnpm -C ui exec vitest run --configLoader runner tests/library/compare.test.ts` (4/4, jsdom/WSL2) |
| AC-U02-16 | REQ-U02-19, -20 | TC-INT-LIB-005, TC-INT-IO-003 | Một phần: tầng `literaw-io::library::fsops` đạt (9/9 integration + 3/3 unit: gom ảnh + sidecar + `.bak`, xóa/khôi phục Thùng rác freedesktop/WSL2, chặn UNC, đổi tên/di chuyển không ghi đè, rollback, khác ổ copy+verify+Thùng rác, hash ảnh gốc giữ nguyên, không lộ đường dẫn); Recycle Bin Windows (`IShellItem`) chạy trên CI Windows và gắn lưới chờ IPC/UI | `cargo test -p literaw-io --test fsops`; `cargo test -p literaw-io --lib fsops`; `cargo deny check` |
| AC-U02-17 | REQ-U02-21 | TC-INT-LIB-006 | Đạt: 100 tệp (96 hợp lệ + cắt cụt + 0 byte + JPEG đổi đuôi `.NEF` + tệp làm abort tiến trình con decoder): 4 tệp lỗi có đúng mã (`E_DECODE_CORRUPT` / `E_DECODE_UNSUPPORTED_CAMERA`), `crash_marked=1`, 96 ảnh còn lại có đủ thumbnail 256/1024, decoder khởi động lại đúng 1 lần, không thử lại tệp crash trong phiên, không lộ đường dẫn | `cargo test -p literaw-app --test thumbs` (ext4/WSL2) |
| AC-U02-18 | REQ-U02-22 | TC-INT-IO-004, TC-E2E-LIB-006 | Một phần: TC-INT-IO-004 đạt (probe mất thư mục/quyền/timeout, hàng đợi sao/cờ); TC-E2E-LIB-006 mới ở mức component (banner chưa gắn vào app, chưa có lưới); SMB thật và đo frame chưa chạy | `cargo test -p literaw-io --test watch`; `cargo test -p literaw-io --lib`; `pnpm test` (OfflineBanner) |
| AC-U02-19 | REQ-U02-23, -24 | TC-INT-IO-006, TC-INT-LIB-007 | Một phần: TC-INT-IO-006 đạt (diff F5); `scan_10k` quét đầu 223 ms, làm mới 24 ms (WSL2); TC-INT-LIB-007 đạt ở mức watcher + diff (20 thêm, 5 xóa, < 3 s, ext4); watcher/flag `library-watch` và lưới chưa gắn vào app; NTFS/Explorer chưa chạy | `cargo test -p literaw-io --test library_scan --test watch`; `cargo bench -p literaw-io --bench scan` |
| AC-U02-20 | REQ-U02-25 | TC-INT-LIB-008 | Một phần: lịch render, nhường khi đang tương tác, etag + `lib://thumb-ready`, badge đạt với renderer giả. Chưa gắn vào app (chờ renderer P11 thật, T-P11-15) nên chưa đo độ sáng, mốc 10 s, TC-PERF-PIPE-001 | `cargo test -p literaw-app --test edited_thumbs` (4/4) |
| AC-U02-21 | REQ-U02-26 | TC-INT-LIB-009 | Một phần: đạt với log (TRACE), payload event và lỗi IPC; gói chẩn đoán chưa dựng trực tiếp; đường dẫn Windows chưa chạy | `cargo test -p literaw-app --test lib_ipc` (ext4/WSL2) |
| AC-U02-22 | REQ-U02-27 | TC-INT-IO-005, TC-E2E-018 | Một phần: TC-INT-IO-005 đạt NFD + đường dẫn > 260 (ext4); UNC chỉ ở mức chuẩn hóa chuỗi; NTFS/SMB thật chưa chạy; TC-E2E-018 phần thư viện đã viết (`ui/e2e/library/library.spec.ts`), chưa chạy | `cargo test -p literaw-io --test library_scan` |
| AC-U02-23 | REQ-U02-28 | TC-PERF-LIB-006 | Chưa chạy: `tools/bench/library_soak/soak.spec.ts` đã viết (heap JS trên bản web với core giả, không phải working set của app Windows) | `pnpm exec playwright test -c tools/bench/library_soak --project soak` |
| AC-U02-24 | REQ-U02-29 | TC-E2E-013, TC-E2E-LIB-007 | Một phần: TC-E2E-LIB-007 mức component đạt (chỉ bàn phím: chọn 10 ảnh, chấm 5 sao); lọc, loupe (T-U02-14) và TC-E2E-013 chưa chạy; TC-E2E-013 phần thư viện đã viết (`ui/e2e/library/library.spec.ts`), chưa chạy | `pnpm -C ui exec vitest run --configLoader runner tests/library` (jsdom/WSL2) |
| AC-U02-25 | REQ-U02-30 | TC-INT-BAT (U08), TC-INT-LIB-010 (đề xuất) | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-LIB-001…008, TC-INT-LIB-001…009, TC-E2E-LIB-001…007, TC-PERF-LIB-001…006.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike (T-U02-01): `read_dir` 10k tệp SSD / SMB | (tham khảo) | ext4/WSL2 warm: 10,9 ms (10 024 tệp + metadata); NTFS/SMB chưa đo (cần máy Windows Tier B) | WSL2, 32 luồng (chưa phải Tier B) | Một phần |
| Spike (T-U02-01): ảnh nhúng 2560 px → Lanczos3 → turbojpeg q85 (1024+256), qua tiến trình decoder | ≥ 50 ảnh/s (DEC-024) | 1 tiến trình 23,2/s · 2 tiến trình 46,0/s · 4 tiến trình 91,9/s (libjpeg-turbo **không SIMD**, ảnh nhiễu = xấu nhất) | WSL2, 32 luồng | Gần đạt; xem `spikes/u02-thumbs/README.md` |

**Kết luận spike T-U02-01:** thông lượng tỉ lệ tuyến tính theo số tiến trình (IPC không đáng kể). DEC-024 (≥ 50/s) khả thi: 2 tiến trình đạt 46/s ngay cả khi không SIMD và ảnh xấu nhất; với NASM/SIMD trên Windows kỳ vọng vượt 50/s. **Đề xuất pool mặc định = 2 tiến trình** (`min(2, cores/2)`), cho phép tăng tới 4 khi máy nhiều lõi và thư mục mở lần đầu. Chưa cần đổi DEC-024; đo lại trên Tier B Windows (NTFS/SMB, có SIMD) trước khi khoá.
| Mở thư mục 1.000 tệp → trang đầu / thumbnail đầu | ≤ 300 ms / < 1 s | | Tier B, SSD | |
| Thumbnail lần đầu (ảnh nhúng) | ≥ 50 ảnh/s | 60,8 ảnh/s (200 DNG tổng hợp 2560×1706 → 2 tiến trình decoder → Lanczos3 → turbojpeg q85 không SIMD → SQLite WAL; ~7,1 KB/256 + ~83,2 KB/1024); Tier B Windows chưa đo | WSL2 ext4 (chưa phải Tier B) | Một phần |
| Thumbnail từ cache | ≥ 150 ảnh/s | 84 431 ảnh/s (256 px) · 36 006 ảnh/s (1024 px) đọc từ `index.db` WAL; Tier B Windows chưa đo | WSL2 ext4 (chưa phải Tier B) | Một phần |
| Cuộn 5.000 / 10.000 ảnh; RAM thêm | ≥ 55 / ≥ 30 FPS; < 150 MB | | Tier B, 1920×1080 | |
| Lọc + sắp xếp 5.000 ảnh p95 | ≤ 200 ms | 1,70 ms (p50 = 1,13 ms, 600 truy vấn debug trên 5.000 ảnh); Tier B Windows chưa đo | WSL2 ext4 (chưa phải Tier B) | Một phần |
| Loupe ảnh kế p95 | ≤ 150 ms | | Tier B | |
| Soak 500 lần mở/đóng thư mục, tăng RAM | < 5 % | Chưa đo: Chromium không khởi động được trên máy dev (thiếu `libnspr4.so`), CI chưa gọi cấu hình này | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng (thumbnail đã chỉnh kiểm ở SPEC-P11/P12). Ảnh chụp lưới/loupe/so sánh vi/en: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `library.*` mới (spec §6)  - [ ] tooltip 4 trường mọi control  - [ ] guide anchor hợp lệ  - [ ] axe 0 serious/critical, lưới `role="grid"`

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 2.1, 2.2, 3.4, 5, 6.1, 11, 12.1, 12.2, 13
- [ ] 0 đường dẫn trong log/event/gói chẩn đoán (TC-INT-LIB-009)

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U02-01…11 (spec §9).
- V-U02-Q08: kết quả đo/xác nhận từ Q-U02-08 phải ghi vào báo cáo xác minh trước khi Release (xem spec §9).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___
