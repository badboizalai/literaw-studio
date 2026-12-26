---
id: VER-P01
spec: SPEC-P01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P01

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P01-01 | REQ-P01-01, -02, -03 | TC-INT-RAW-001, -002, -004, -005, -006, -008, -009 | Một phần (T-P01-20: DNG tổng hợp Bayer/X-Trans → mosaic đúng từng mẫu; bộ P01-core chưa chạy) | `cargo test -p literaw-raw --test decode` → 9 passed |
| AC-P01-02 | REQ-P01-02 | TC-UNIT-RAW-005, TC-UNIT-RAW-015 | Pass (T-P01-04; CFA dựng từ hàm kiểu `libraw_COLOR` mô phỏng — nối `LibRawHandle` thật ở T-P01-03/13. T-P01-05: `ColorData` từ `cblack` tổng hợp và DNG tổng hợp qua LibRaw thật; chưa đo trên tệp RAW thật của hãng. T-P01-20: nối `libraw_COLOR` thật, DNG `ActiveArea` lề chẵn/lẻ) | `cargo test -p literaw-raw --test cfa` → 7 passed; `--test color` → 7 passed; `--test decode` → 9 passed |
| AC-P01-03 | REQ-P01-04, -05 | TC-INT-RAW-010, TC-PERF-RAW-002 | Pass một phần (T-P01-08; DNG tổng hợp: chọn preview, orientation, hỏng/không có → `Ok(None)`; bitmap chờ T-P01-09; bộ 20 tệp 24MP của 7 hãng, Tier B và peak RAM chưa đo) | `cargo test -p literaw-raw --test preview` → 6 passed |
| AC-P01-04 | REQ-P01-06, -07 | TC-UNIT-RAW-003, TC-INT-RAW-014, TC-INT-RAW-003 | Một phần (TC-UNIT-RAW-003 Pass: IPTC T-P01-11, EXIF/GPS/offset T-P01-10; TC-UNIT-RAW-016 schema Pass trên DNG tổng hợp, 23 trường có giá trị; rating/label/subject/location: parser `xmp.rs` Pass (T-P01-12; XXE/entity lồng/DOCTYPE → bỏ qua XMP; chưa nối vào `ImageMeta`); maker-note Fuji, CR3/RAF và TC-INT chờ T-P01-13) | `cargo test -p literaw-raw --test meta` → 8 passed (gồm tên lens từ maker note Canon); `--lib` (`panasonic_lens_name_is_read_from_the_maker_note`); `--test iptc` |
| AC-P01-05 | REQ-P01-08 | TC-INT-RAW-012, TC-INT-RAW-017, TC-UNIT-RAW-014 | Một phần (TC-UNIT-RAW-014 Pass, T-P01-02; T-P01-20: `decode` trên DNG cắt cụt/byte rác trả lỗi kiểm soát); T-P01-13: TC-INT-RAW-017 Pass, TC-INT-RAW-012 cắt cụt/0 byte Pass trên DNG tổng hợp; T-P01-15: header ngẫu nhiên dưới đuôi RAW → `Corrupt` Pass | `cargo test -p literaw-raw` → `tc_unit_raw_014_*`; `--test decode` → 10 passed; `--test brands` → 3 passed, 1 ignored |
| AC-P01-06 | REQ-P01-09 | TC-UNIT-RAW-004 | Pass (T-P01-01, chạy lại ở T-P01-19) | `cargo test -p literaw-app` → `ipc::error::tests::raw_error_mapping` ok |
| AC-P01-07 | REQ-P01-10 | TC-UNIT-RAW-006, TC-INT-RAW-002, TC-INT-RAW-016 | Pass một phần (T-P01-06; DNG khai báo 100k×100k → `Limit{pixels}` ≤ 50 ms từ header TIFF; T-P01-20: đường decode gọi `check_header`/`check_dimensions`, vượt pixel/cạnh/bộ nhớ/thời gian → `Limit`; T-P01-17: TC-PERF-RAW-004 & TC-INT-RAW-016 Pass trên DNG tổng hợp với allocator đếm ≤ 1,15 × mosaic + 64 MB; GFX100S II 102MP thật và Tier B còn chờ) | `cargo test -p literaw-raw --test limits` → 6 passed; `--test decode` → 10 passed; `--test decode_ram` → 1 passed |
| AC-P01-08 | REQ-P01-11 | TC-UNIT-RAW-007 | Pass một phần (T-P01-03; DNG tổng hợp 64×48: hủy tại callback open/unpack ≤ 100 ms → `Cancelled`, `max_time` → `Limit{time}`, 200 chu kỳ không rò theo glibc `mallinfo2`; đo CR3 61MP + job ASan còn chờ. T-P01-20: token đã hủy → `decode` trả `Cancelled`) | `cargo test -p literaw-raw --test handle` → 5 passed; `--test decode` → 9 passed |
| AC-P01-09 | REQ-P01-12, -13, -14 | TC-INT-IO-005, TC-INT-IO-003, TC-INT-IO-004, TC-UNIT-IO-003 | Một phần (TC-UNIT-IO-003 Pass, T-P01-02; T-P01-20: `decode` không đổi nội dung/mtime tệp gốc) | `cargo test -p literaw-raw` → `tc_unit_io_003_*`; `--test decode` → 9 passed |
| AC-P01-10 | REQ-P01-15 | TC-INT-RAW-015 | Một phần (T-P01-16: 4 luồng × 25 lần trên 4 DNG tổng hợp, blake3(mosaic) bằng tuần tự; 4 hãng + ASan chưa chạy) | `cargo test -p literaw-raw --test concurrency` → 1 passed |
| AC-P01-11 | REQ-P01-16 | TC-UNIT-RAW-008 | Một phần (T-P01-16: đổi tên/di chuyển, sửa byte đầu/cuối, `fast_hash_file` Pass trên Linux; đối chiếu Win/Linux do job `raw-compare`, chờ CI) | `cargo test -p literaw-raw --lib hash` → 3 passed |
| AC-P01-12 | REQ-P01-18 | TC-UNIT-RAW-010, -011, -012, -013 | Một phần (T-P01-14: 4 target + job CI; replay 4 × 3000 lượt đột biến từ seed Pass; ASan 60 s/target cục bộ, không instrument LibRaw: 010, 012, 013 sạch, 011 lỗi schema `/dims/*` đã sửa ở T-P01-15 (input của CI trong `fuzz/regressions/decode_meta_only`); T-P01-15: ASan 180 s × 4 tiến trình/target cục bộ, không instrument LibRaw: 4 target 0 crash/timeout/OOM (`decode_full` chạy bản cục bộ gọi `LibRawDecoder::decode`, chưa commit); follow-up T-P01-15: sửa `ColorData::from_libraw` từ chối mức đen ≥ trắng / không hữu hạn, thêm 2 input hồi quy `fuzz/regressions/decode_full` và test `decode_full_regressions` Pass; nightly/weekly trên CI, corpus ≥ 10 000 tệp và XMP còn chờ) | `cargo test -p literaw-raw --test decode_full_regressions`; `cargo +nightly fuzz run --fuzz-dir crates/literaw-raw/fuzz <target>` |
| AC-P01-13 | REQ-P01-19 | TC-INT-RAW-013, TC-INT-RAW-011 | Một phần (T-P01-18: TC-INT-RAW-013 Pass trên DNG tổng hợp, LibRaw = rawler; cây release `literaw-app` không có `rawler`, bản release bật feature là lỗi biên dịch; chưa chạy trên bộ P01-core, CI chưa có job `--features rawler`; TC-INT-RAW-011 chưa chạy) | `cargo test -p literaw-raw --features rawler --test rawler_ab` → 4 passed |
| AC-P01-14 | REQ-P01-01 | TC-PERF-RAW-001 | Pass một phần (T-P01-17: Criterion bench `decode` chạy xanh trên DNG tổng hợp; bộ tệp 24MP/26MP/61MP thật trên Tier B còn chờ) | `cargo bench -p literaw-raw --bench decode -- --test` → 2/2 Success |
| AC-P01-15 | REQ-P01-17 | TC-UNIT-RAW-009 | Pass (T-P01-17: span `decode{format, ms, mp}` mức DEBUG khi decode DNG có đường dẫn tiếng Việt + Artist + Serial; không rò rỉ PII) | `cargo test -p literaw-raw --test decode_span` → 1 passed |
| AC-P01-17 | REQ-P01-21 | TC-UNIT-RAW-016 | Chưa chạy | |
| AC-P01-16 | REQ-P01-20 | TC-INT-RAW-007, TC-INT-RAW-011 | Một phần (T-P01-19: bảng LibRaw ghim ghi giới hạn NEF HE/HE*; thông báo vi/en có make, model và gợi ý DNG. Còn chờ mẫu NEF/P01-core và kiểm tra mở ảnh trong UI.) | `node --test tools/camera-matrix/generate.test.mjs` → 2 pass; `node tools/camera-matrix/generate.mjs --check` → bảng cập nhật; `pnpm test` → 661 test UI đạt, gồm thông báo vi/en có và thiếu metadata |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-RAW-005…016 (005 CFA P, 006 limits E, 007 cancel E, 008 fast_hash P, 009 span redaction E, 010–013 fuzz F, 014 sniff E, 015 cblack/DNG E, 016 meta↔schema S), TC-PERF-RAW-001…004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Decode 24MP p95 | ≤ 300 ms | | Tier B | |
| Decode RAF X-Trans 26MP p95 | ≤ 400 ms | | Tier B | |
| Decode 61MP p95 | ≤ 700 ms | | Tier B | |
| Embedded preview 24MP p95 | ≤ 120 ms | 0,15 ms trung bình (không phải p95; DNG tổng hợp 30 MB, preview 1 MB, cache ấm) | WSL dev, không phải Tier B | Chưa kết luận |
| Throughput preview 8 luồng | ≥ 150 ảnh/s | ~15 000 ảnh/s (TC-PERF-RAW-003, DNG tổng hợp, cache ấm) | WSL dev, không phải Tier B | Chưa kết luận |
| Metadata-only p95 | ≤ 15 ms | | Tier B | |
| Peak RAM decode 102MP | ≤ 1,2 GB | | Tier B | |
| Hủy | ≤ 100 ms | | CI | |
| Tỷ lệ mở được bộ 200 RAW | ≥ 95% | | CI | |
| Fuzz | 0 crash mới 7 ngày; replay ≥ 10 000 | | CI Linux | |

## 3. Golden/Ảnh
- Không có golden pixel. Snapshot: `expected/*.json` (metadata + blake3 mosaic) — Win vs Linux khớp: ___ / ___ tệp.
- Báo cáo A/B rawler: link `ab-report.json` (chưa có trên tệp thật). Tạo: `cargo run -p literaw-raw --features rawler --example ab-report -- ab-report.json <tệp|thư mục>...`

## 4. i18n / Tooltip / Guide / A11y
- [x] Thông báo `common.error.decode_unsupported_camera` vi/en có tên máy ảnh và gợi ý DNG. T-P01-19 dùng mã lỗi hiện hành của F04.
- [x] [FAQ](../../../docs/09-user-guide/12-cau-hoi-thuong-gap.md#may-anh-khong-ho-tro) và [bảng máy ảnh](../../../docs/09-user-guide/may-anh-ho-tro.md).
- [x] Không áp dụng tooltip/A11y vì tác vụ không thêm control UI.

## 5. Hiến chương
- [ ] Điều 1.1 (chỉ-đọc), 1.4 (log không PII), 8 (LibRaw DLL, rawler không ship), 12.1 (fuzz, không crash)

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P01-01…09; danh sách máy ảnh không hỗ trợ đã biết (vd. NEF HE* nếu có).
- V-P01-Q02: kết quả đo/xác nhận từ Q-P01-02 phải ghi vào báo cáo xác minh trước khi Release (xem spec §9). **Đo sớm (T-P01-08, Linux, DNG tổng hợp 64 MB, đã đẩy khỏi page cache, `MADV_RANDOM`, `mincore`):** `open_buffer` chỉ nạp 8 KB → không đọc toàn buffer với TIFF/DNG; chưa đo CR3/RAF/RW2/ORF và Windows.
- V-P01-Q08: kết quả đo/xác nhận từ Q-P01-08 phải ghi vào báo cáo xác minh trước khi Release (xem spec §9).
- V-P01-Q09: kết quả đo/xác nhận từ Q-P01-09 phải ghi vào báo cáo xác minh trước khi Release (xem spec §9).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
