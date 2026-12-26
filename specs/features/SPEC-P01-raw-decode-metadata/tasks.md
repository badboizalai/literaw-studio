---
id: TASKS-P01
spec: SPEC-P01
status: Draft
---
# Tasks — SPEC-P01

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap`/`expect` ngoài test; mọi `unsafe` có `// SAFETY:`; i18n vi+en cho key lỗi mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved; `cargo deny check` xanh khi thêm dep; không commit tệp RAW > 2 MB.

Đồ thị: `01 → 02 → 03 → {04, 05, 06}`; `04 → 07`; `03 → 08 → 09`; `{05, 06} → 10`; `03 → 11 → 12`; `{04, 08, 10} → 13`; `03 → 14 → 15`; `13 → 16`; `13 → 17`; `{04, 08} → 18`; tất cả → 19. IMP: IMP-RAW-002, -003, -004, -008, -009.

## T-P01-01 — Kiểu lõi + trait `RawDecoder` + `RawError` + map ErrorCode
- **Refs:** REQ-P01-08, REQ-P01-09, AC-P01-06, `contracts/raw_types.rs`
- **Depends:** SPEC-F04 T-F04-02 (ErrorCode), SPEC-F00
- **Files:** `crates/literaw-core/src/raw.rs`, `crates/literaw-core/src/error.rs` (biến thể `Decode`), tests
- **Mô tả:** Định nghĩa kiểu không phụ thuộc FFI; `to_error_code`; test bảng: mỗi biến thể → 1 mã, key tồn tại trong `locales/*.json`.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #23)

## T-P01-02 — `RawSource`: mở chỉ-đọc, long path, loại ổ, mmap/buffered, sniff magic
- **Refs:** REQ-P01-12, REQ-P01-13, REQ-P01-14, AC-P01-09, AC-P01-05 (NotRaw)
- **Depends:** T-P01-01
- **Files:** `crates/literaw-raw/src/source.rs`, `crates/literaw-raw/Cargo.toml`, tests
- **Mô tả:** `RawSource`: mở chỉ-đọc, long path, loại ổ, mmap/buffered, sniff magic.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IO-003 (audit OpenOptions), TC-UNIT-RAW-014 (sniff bảng magic, JPEG đổi đuôi → NotRaw)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P01-03 — Mở rộng bindings + `LibRawHandle` RAII + callback an toàn
- **Refs:** REQ-P01-01, REQ-P01-11, `contracts/libraw-sys-surface.md`
- **Depends:** T-P01-02, SPEC-F01 (crate `literaw-raw-sys` đã merge sau Go)
- **Files:** `crates/literaw-raw-sys/build.rs` (allowlist), `crates/literaw-raw-sys/src/bindings/*.rs` (regen), `crates/literaw-raw/src/handle.rs`
- **Mô tả:** init/open_buffer/unpack/recycle/close; progress/memerror/dataerror handler bọc `catch_unwind`; Drop luôn close.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus review `unsafe`)
- **Test trước:** TC-UNIT-RAW-007 (hủy ≤ 100 ms, không rò — allocator đếm), Miri không áp dụng (FFI) → test leak bằng ASan job
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #193)

## T-P01-04 — Copy vùng active + chuẩn hóa CFA (Bayer/X-Trans) + `Cfa` API
- **Refs:** REQ-P01-02, REQ-P01-03, AC-P01-02
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/src/cfa.rs`, `crates/literaw-raw/src/lib.rs`, tests
- **Mô tả:** Copy vùng active + chuẩn hóa CFA (Bayer/X-Trans) + `Cfa` API.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-005 (proptest tuần hoàn + shift; ảnh mảng màu mỗi hãng)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #148)

## T-P01-05 — `ColorData`: black/cblack pattern, white, WB as-shot, cam_xyz, DNG tags
- **Refs:** REQ-P01-02
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/src/color.rs`, tests
- **Mô tả:** `ColorData`: black/cblack pattern, white, WB as-shot, cam_xyz, DNG tags.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-015 (cblack 4 + pattern 6×6 tổng hợp; DNG ColorMatrix/ForwardMatrix đọc đúng từ fixture DNG nhỏ)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #232)

## T-P01-06 — Giới hạn tài nguyên + ước tính bộ nhớ + timeout
- **Refs:** REQ-P01-10, AC-P01-07
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/src/limits.rs`, tests, `tests/fixtures/huge_dims.dng` (tệp nhỏ khai báo 100k×100k, tự tạo)
- **Mô tả:** Giới hạn tài nguyên + ước tính bộ nhớ + timeout.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-006
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #245)

## T-P01-07 — Orientation (`flip` → EXIF 1–8) + bảng ngoại lệ preview theo hãng
- **Refs:** REQ-P01-04, REQ-P01-02
- **Depends:** T-P01-04
- **Files:** `crates/literaw-raw/src/orientation.rs`, tests
- **Mô tả:** Orientation (`flip` → EXIF 1–8) + bảng ngoại lệ preview theo hãng.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-001
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo

## T-P01-08 — Embedded preview: `thumbs_list`, chọn, tách bytes, kiểm hợp lệ, đo throughput mmap
- **Refs:** REQ-P01-04, REQ-P01-05, AC-P01-03
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/src/preview.rs`, `crates/literaw-raw/benches/preview.rs`, tests
- **Mô tả:** Kèm đo sớm "LibRaw có chạm toàn buffer khi open_buffer không" (đếm page fault/`mincore`) → ghi kết quả vào V-P01-Q02 (verification.md).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-RAW-010, TC-PERF-RAW-002, TC-PERF-RAW-003
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #204)

## T-P01-09 — Preview bitmap → JPEG q90 (turbojpeg)
- **Refs:** REQ-P01-04
- **Depends:** T-P01-08
- **Files:** `crates/literaw-raw/src/preview.rs`, tests
- **Mô tả:** Preview bitmap → JPEG q90 (turbojpeg).
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** unit với fixture bitmap thumbnail tổng hợp
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #221)

## T-P01-10 — `metadata()`: gộp LibRaw + kamadak-exif, thời gian/offset, GPS, serial gating
- **Refs:** REQ-P01-06, REQ-P01-07, AC-P01-04
- **Depends:** T-P01-05, T-P01-06
- **Files:** `crates/literaw-raw/src/meta.rs`, tests
- **Mô tả:** `metadata()`: gộp LibRaw + kamadak-exif, thời gian/offset, GPS, serial gating.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-003, TC-UNIT-RAW-016 (serialize ↔ `raw-meta.schema.json` validate)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #254)

## T-P01-11 — Parser IPTC IIM tối thiểu (charset, giới hạn, NFC)
- **Refs:** REQ-P01-07
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/src/iptc.rs`, tests
- **Mô tả:** Parser IPTC IIM tối thiểu (charset, giới hạn, NFC).
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-003 (tiếng Việt), proptest không panic (TC-UNIT-RAW-013 phần IPTC)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #248)

## T-P01-12 — XMP nhúng an toàn (quick-xml, không DTD): rating/label/subject/location
- **Refs:** REQ-P01-06
- **Depends:** T-P01-11
- **Files:** `crates/literaw-raw/src/xmp.rs`, tests
- **Mô tả:** XMP nhúng an toàn (quick-xml, không DTD): rating/label/subject/location.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** payload XXE/entity lồng → bỏ qua XMP, không lỗi decode
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #314)

## T-P01-13 — Integration theo hãng: bộ P01-core + expected snapshot + manifest tải dữ liệu
- **Refs:** AC-P01-01, AC-P01-04, AC-P01-05, AC-P01-16
- **Depends:** T-P01-04, T-P01-08, T-P01-10
- **Files:** `crates/literaw-testkit/raw/manifest.toml`, `crates/literaw-testkit/raw/expected/*.json`, `crates/literaw-raw/tests/brands.rs`, `tools/fetch-testdata/`
- **Mô tả:** Integration theo hãng: bộ P01-core + expected snapshot + manifest tải dữ liệu.
- **Routing:** model=haiku · effort=medium · agent=test-writer (duyệt expected: Core Engineer)
- **Test trước:** TC-INT-RAW-001…009, -012, -014, -017
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Todo (một phần: harness, công cụ tải, TC-INT-RAW-017 và một phần -012; chưa có manifest thật + `expected/*.json`)

## T-P01-14 — Fuzz targets + corpus + dictionary + job CI (replay PR, nightly, weekly ASan)
- **Refs:** REQ-P01-18, AC-P01-12, `contracts/fuzz-targets.md`
- **Depends:** T-P01-03
- **Files:** `crates/literaw-raw/fuzz/**`, `.github/workflows/fuzz.yml`, `tools/fuzz/shrink-raw`; CHG đề xuất biến `LIBRAW_SANITIZE` cho F01
- **Mô tả:** Fuzz targets + corpus + dictionary + job CI (replay PR, nightly, weekly ASan).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-RAW-010…013
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #261)

## T-P01-15 — Sửa lỗi fuzz vòng 1 + regression corpus
- **Refs:** REQ-P01-08, NFR-032
- **Depends:** T-P01-14
- **Files:** `crates/literaw-raw/src/**`, `crates/literaw-raw/fuzz/regressions/**`
- **Mô tả:** Sửa lỗi fuzz vòng 1 + regression corpus.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu crash nằm trong LibRaw → báo upstream + giới hạn phòng vệ)
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #288)

## T-P01-16 — Song song + xác định + đối chiếu Win/Linux + `fast_hash`
- **Refs:** REQ-P01-15, REQ-P01-16, AC-P01-10, AC-P01-11
- **Depends:** T-P01-13
- **Files:** `crates/literaw-raw/src/hash.rs`, `crates/literaw-raw/tests/concurrency.rs`, `.github/workflows/ci.yml` (job so sánh artifact blake3)
- **Mô tả:** Song song + xác định + đối chiếu Win/Linux + `fast_hash`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-RAW-015, TC-UNIT-RAW-008
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #296)

## T-P01-17 — Benchmark decode/RAM + span `decode` đã che
- **Refs:** REQ-P01-17, AC-P01-14, AC-P01-15, spec §5
- **Depends:** T-P01-13, SPEC-F06 T-F06-04
- **Files:** `crates/literaw-raw/benches/decode.rs`, `crates/literaw-raw/src/lib.rs` (span), tests
- **Mô tả:** Benchmark decode/RAM + span `decode` đã che.
- **Routing:** model=haiku · effort=low · agent=implementer-rust
- **Test trước:** TC-PERF-RAW-001, TC-PERF-RAW-004, TC-UNIT-RAW-009, TC-INT-RAW-016
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #469)

## T-P01-18 — Feature `rawler` (dev-only) + báo cáo A/B + chặn release
- **Refs:** REQ-P01-19, AC-P01-13
- **Depends:** T-P01-04, T-P01-08
- **Files:** `crates/literaw-raw/src/rawler_ab.rs`, `crates/literaw-raw/Cargo.toml` (optional dep), `deny.toml` (cấm `rawler` trong graph release), `tools/ab-report/`
- **Mô tả:** Feature `rawler` (dev-only) + báo cáo A/B + chặn release.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-RAW-013
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #323)

## T-P01-19 — Bảng máy ảnh hỗ trợ (sinh tự động) + key lỗi i18n + verification + RTM
- **Refs:** REQ-P01-20, AC-P01-16, mọi AC-P01-*
- **Depends:** tất cả
- **Files:** `tools/camera-matrix/`, `docs/09-user-guide/` (bảng sinh), `locales/vi.json`, `locales/en.json` (nếu thêm `common.error.decode_not_raw`), `specs/features/SPEC-P01-raw-decode-metadata/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Bảng máy ảnh hỗ trợ (sinh tự động) + key lỗi i18n + verification + RTM.
- **Routing:** model=haiku · effort=low · agent=i18n-translator + test-writer
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #510)
- **Chi phí agent (ghi sau):** tokens/thời gian

## T-P01-20 — `LibRawDecoder::decode`: ghép handle, giới hạn, CFA, màu, metadata thành `RawImage`
- **Refs:** REQ-P01-01, REQ-P01-02, REQ-P01-03, REQ-P01-06, REQ-P01-08, REQ-P01-09, REQ-P01-10, REQ-P01-11, REQ-P01-12, `contracts/raw_types.rs`
- **Depends:** T-P01-02, T-P01-03, T-P01-04, T-P01-05, T-P01-06, T-P01-08, T-P01-10
- **Files:** `crates/literaw-raw/src/decoder.rs`, `crates/literaw-raw/src/lib.rs`, `crates/literaw-raw/Cargo.toml`, `crates/literaw-raw/tests/decode.rs`
- **Mô tả:** hiện thực trait `RawDecoder` (`decode`, `metadata`, `embedded_preview`) bằng các phần đã có, không viết lại chúng. Kiểm giới hạn trước khi cấp phát; hủy dừng ở callback tiến trình kế tiếp; tệp gốc chỉ đọc.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** DNG tổng hợp Bayer và X-Trans → mosaic đúng từng mẫu; cắt cụt, 0 byte, không phải RAW → `RawError` đúng loại, không panic; vượt giới hạn → `Limit`; hủy → `Cancelled`; decode song song = tuần tự
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #267)
