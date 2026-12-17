---
id: SPEC-P01
title: RAW decode + metadata + embedded preview (7 hãng) qua literaw-raw-sys, fuzzing
status: Approved
version: 0.1
owner: Tech Lead (A) · Core/Imaging Engineer (R) · QA (C)
refs:
  fr: [FR-001, FR-006, FR-007, FR-009]
  us: [US-001, US-011]
  nfr: [NFR-001, NFR-002, NFR-003, NFR-016, NFR-017, NFR-027, NFR-032, NFR-040]
  adr: [ADR-004, ADR-001, ADR-009]
---
# SPEC-P01 — RAW decode, metadata, embedded preview

> Thuật ngữ: Concept Clarity §2–3 (Tương thích: "7 hãng RAW, ≥ 95% file trong bộ test mở được"; Hiệu năng; Không phá hủy). Hiến chương Điều 1.1 (non-destructive), 1.4, 12.1. Kiến trúc: `02_IMAGE_PIPELINE` node **N00** (Decode) và đầu vào **N01**; `01_ARCHITECTURE_OVERVIEW §6`. Phụ thuộc **SPEC-F01** (crate `literaw-raw-sys`, LibRaw DLL động, OpenMP tắt) và ADR-011 (đề xuất) từ F01.

## 1. Bối cảnh & mục tiêu
Mọi chức năng chỉnh ảnh bắt đầu bằng việc đọc **mosaic thô** + metadata màu đúng. Photographer Việt dùng chủ yếu Fujifilm (X-Trans), Sony, Canon, Nikon; tệp có thể nằm trên ổ mạng/USB với đường dẫn tiếng Việt. Spec này cung cấp crate an toàn `literaw-raw` bọc `literaw-raw-sys`:
1. **Decode** RAW → `RawImage` (mosaic `u16` chuẩn hóa vị trí CFA + black/white + WB as-shot + ma trận màu camera) — đầu vào N01/P03/P04. **Không** dùng demosaic/color của LibRaw ở đường chính (ADR-004).
2. **Metadata** chuẩn hóa `ImageMeta` (≥ 20 trường FR-007) từ LibRaw + EXIF/IPTC/XMP.
3. **Embedded preview** (JPEG nhúng) nhanh cho ảnh tạm (FR-006) và thumbnail (U02).
4. **Lỗi có kiểm soát** + giới hạn tài nguyên + **fuzzing** (NFR-032) — file hỏng không làm crash app.

"7 hãng" (Concept §3, spec map) được hiểu là: **Fujifilm (RAF Bayer + X-Trans), Sony (ARW), Canon (CR2/CR3), Nikon (NEF/NRW), Panasonic (RW2), OM System/Olympus (ORF), DNG** (Leica/Pentax/điện thoại/Adobe converter) — xem Q-P01-01.

## 2. Phạm vi
- Trong phạm vi:
  - Crate `literaw-raw`: trait `RawDecoder` (định nghĩa trong `literaw-core`, ADR-004), backend `LibRawDecoder`; RAII handle; một instance LibRaw/thread.
  - Nguồn dữ liệu: đọc tệp an toàn chỉ-đọc (Unicode, > 260 ký tự, UNC, USB), memory-map trên ổ cục bộ, đọc vào bộ nhớ trên ổ mạng/tháo rời; nhận diện định dạng bằng magic bytes (không tin đuôi tệp).
  - `RawImage`: mosaic (vùng active, đã cắt margin), CFA pattern (Bayer 2×2 / X-Trans 6×6) chuẩn hóa về gốc (0,0) của vùng active, black level theo kênh/pattern (`cblack`), white level, WB as-shot, ma trận `cam_xyz`/`rgb_cam`, DNG ColorMatrix/ForwardMatrix/CalibrationIlluminant, orientation, kích thước.
  - `ImageMeta`: camera, ống kính, phơi sáng, ngày giờ (múi giờ), GPS, tác giả/bản quyền, IPTC (UTF-8), rating/label từ XMP nhúng; Fuji DR (DR100/200/400), film simulation (nếu có).
  - Embedded preview: chọn preview lớn nhất ≤ giới hạn, xuất bytes JPEG gốc (không giải mã lại) + orientation; trường hợp bitmap (PPM) → mã hóa JPEG chất lượng 90.
  - `fast_hash` (blake3: 64 KB đầu + 64 KB cuối + kích thước) để nhận diện ảnh (P13, U02).
  - Ánh xạ lỗi LibRaw → `RawError` → mã IPC (`E_DECODE_*`, SPEC-F04).
  - Giới hạn tài nguyên (pixel, bộ nhớ, thời gian) + hủy (CancellationToken qua progress callback).
  - Fuzz targets (cargo-fuzz, libFuzzer) + job ASan; corpus từ raw.pixls.us (CC0).
  - Bảng hỗ trợ máy ảnh sinh tự động + danh sách "không hỗ trợ" (IMP-RAW-009).
  - Feature `rawler` (dev-only, A/B mosaic equality, IMP-RAW-004) — **không ship**.
- **Ngoài phạm vi (Out of scope):**
  - Demosaic (SPEC-P03), black-subtract trên GPU/N01 kernel (P03), màu/DCP/working space (P04), lensfun (P10).
  - Codec ảnh không-RAW: JPEG/TIFF/PNG/HEIC/WebP (FR-002, IMP-RAW-005/006) — chưa có spec sở hữu trong 04_SPEC_MAP (Q-P01-07). P01 chỉ **nhận diện** và trả `NotRaw` để router chuyển.
  - Cache thumbnail SQLite, quét thư mục, watcher (SPEC-U02, IMP-IO-003/004/005).
  - Ghi metadata (export, P12); đọc XMP sidecar `.xmp` của Lightroom cạnh RAW (TC-INT-IO-015, thuộc U02).
  - Cô lập decode sang worker process (NFR-040 — v1.1, Q-P01-03).
  - Nikon HE/HE* nếu LibRaw chưa hỗ trợ → lỗi thân thiện (TC-INT-RAW-007).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P01-01 | Ubiquitous | `literaw-raw` SHALL decode các định dạng RAF (Bayer, X-Trans), ARW, CR2, CR3 (gồm C-RAW), NEF, NRW, RW2, ORF, DNG (gồm linear DNG, lossy DNG) qua LibRaw (`literaw-raw-sys`, DLL động), chỉ dùng `open_*` + `unpack` + đọc `libraw_data_t`; SHALL không gọi `dcraw_process`/`raw2image_ex` ở đường chính. | FR-001, ADR-004 |
| REQ-P01-02 | Ubiquitous | `RawImage` SHALL chứa mosaic `u16` của **vùng active** (đã cắt `left_margin/top_margin`), CFA pattern đã dịch pha về gốc vùng active, `black_per_cfa` (gộp `black` + `cblack[0..3]` + pattern `cblack[6..]`), `white`, `wb_as_shot` (chuẩn hóa G=1), `cam_to_xyz` 3×3 (từ `cam_xyz`), `orientation` (EXIF 1–8), kích thước, `bits_per_sample`, và với DNG: ColorMatrix1/2, ForwardMatrix1/2, CalibrationIlluminant1/2, AsShotNeutral, BaselineExposure. | FR-001, 02_PIPELINE N00/N01 |
| REQ-P01-03 | Ubiquitous | Bộ decode SHALL hỗ trợ đúng X-Trans 6×6 (`xtrans[6][6]`) và Bayer 2×2 (`filters`), và SHALL từ chối (lỗi `Unsupported{reason:"cfa"}`) CFA khác (Foveon, 4-color CYGM, monochrome sensor chưa hỗ trợ) thay vì xuất dữ liệu sai. | FR-001, FR-008 (đầu vào) |
| REQ-P01-04 | Event | WHEN được yêu cầu preview nhúng, hệ thống SHALL trả preview JPEG lớn nhất có cạnh dài ≤ `max_edge` (mặc định 2 560 px; không có thì preview lớn nhất có) cùng orientation và kích thước, **không** decode mosaic. | FR-006, NFR-003 |
| REQ-P01-05 | Unwanted | IF tệp không có preview nhúng hoặc preview hỏng THEN hệ thống SHALL trả `Ok(None)` (không lỗi) để lớp trên dùng half-size demosaic (P03/U02). | FR-006, P7 |
| REQ-P01-06 | Ubiquitous | Hệ thống SHALL trích `ImageMeta` gồm tối thiểu 22 trường (contracts `raw-meta.schema.json`): make, model, lens (model, make, focal range, max aperture), serial (tùy chọn, mặc định không xuất UI), ISO, exposure time (phân số), f-number, focal length, focal 35mm, exposure bias, metering, flash, white balance mode, date-time original + offset, GPS (lat, lon, alt), orientation, kích thước gốc/active, artist, copyright, IPTC (caption, keywords, city, country, creator) UTF-8, rating/label XMP, Fuji DR/film sim (nếu có). | FR-007, US-011 |
| REQ-P01-07 | Ubiquitous | Ngày giờ SHALL dùng `OffsetTime(Original)` nếu có; nếu không, SHALL gắn cờ `tz_assumed=local` và UI hiển thị theo múi giờ máy (FR-007); chuỗi IPTC/XMP SHALL giải mã UTF-8 (IPTC CodedCharacterSet `ESC % G`) hoặc Latin-1 dự phòng và chuẩn hóa NFC. | FR-007, TC-UNIT-RAW-003 |
| REQ-P01-08 | Unwanted | IF tệp RAW bị cắt cụt, header hỏng, 0 byte, hoặc là định dạng khác mang đuôi RAW THEN decoder SHALL trả `RawError` có kiểm soát (`Corrupt`, `Truncated`, `NotRaw`, `Unsupported`) — không panic, không UB lan qua FFI, không crash process. | FR-009, NFR-032, Constitution 12.1 |
| REQ-P01-09 | Ubiquitous | Mọi biến thể `RawError` SHALL ánh xạ tới đúng một `ErrorCode` của SPEC-F04 (`E_DECODE_UNSUPPORTED_CAMERA`, `E_DECODE_CORRUPT`, `E_DECODE_LIMIT`, `E_NOT_FOUND`, `E_PERMISSION`, `E_OOM`, `E_CANCELLED`) kèm `params` (vd. `{make, model}`) và message key `common.error.*` có đủ vi/en. | FR-009, TC-UNIT-RAW-004 |
| REQ-P01-10 | Unwanted | IF ảnh vượt giới hạn (mặc định: > 250 MP, cạnh > 32 768 px, bộ nhớ ước tính > `min(2 GB, 0.4·RAM)`, hoặc decode > 20 s) THEN decoder SHALL dừng và trả `Limit{kind}` (`E_DECODE_LIMIT`) trước khi cấp phát vượt mức. | NFR-016/017, NFR-032 |
| REQ-P01-11 | Event | WHEN `CancellationToken` bị hủy trong lúc decode, decoder SHALL dừng tại callback tiến trình kế tiếp của LibRaw (≤ 100 ms) và trả `Cancelled`, giải phóng mọi bộ nhớ. | 01_ARCH §5, TC-INT-IPC-007 |
| REQ-P01-12 | Ubiquitous | Decoder SHALL mở tệp gốc **chỉ đọc** (share read/delete trên Windows), không bao giờ ghi/đổi mtime tệp gốc. | Constitution 1.1, TC-UNIT-IO-003, TC-INT-IO-003 |
| REQ-P01-13 | Ubiquitous | Đường dẫn SHALL hỗ trợ Unicode (tiếng Việt NFC/NFD), > 260 ký tự (tiền tố `\\?\`), UNC và ổ USB; decoder SHALL nhận `&Path`/bytes, không chuyển qua `char*` ANSI. | NFR-027 |
| REQ-P01-14 | State | WHILE tệp nằm trên ổ cục bộ cố định, nguồn SHALL dùng memory-map chỉ-đọc; WHILE tệp nằm trên ổ mạng/tháo rời/OneDrive placeholder, nguồn SHALL đọc vào bộ đệm heap (tránh lỗi trang khi mất kết nối làm crash). | NFR-027, TC-INT-IO-004 |
| REQ-P01-15 | Ubiquitous | Mỗi luồng SHALL dùng instance LibRaw riêng; decode song song N tệp ở N luồng SHALL cho kết quả bit-identical với decode tuần tự. | TC-INT-RAW-015 |
| REQ-P01-16 | Ubiquitous | Hệ thống SHALL tính `fast_hash` = blake3(64 KB đầu ‖ 64 KB cuối ‖ size u64 LE), biểu diễn `b3:` + 32 hex thường (128 bit đầu, khớp `06_DATA_MODEL` `"fast_hash": "b3:…"`), ổn định giữa máy/phiên bản. | 06_DATA_MODEL (sidecar `image.fast_hash`) |
| REQ-P01-17 | Event | WHEN decode thành công, hệ thống SHALL ghi span `decode{format, ms, mp}` (SPEC-F06) với đường dẫn đã che, không log metadata cá nhân (GPS, serial, artist). | Constitution 1.4, REQ-F06-03 |
| REQ-P01-18 | Ubiquitous | Mã nguồn fuzz SHALL có ≥ 4 target (`decode_full`, `decode_meta_only`, `embedded_preview`, `exif_iptc_xmp`) chạy trong CI nightly (10 phút/target) và weekly (≥ 1 giờ/target, ASan); mọi crash tìm thấy SHALL được thêm vào corpus hồi quy. | NFR-032, NFR-040, IMP-RAW-008 |
| REQ-P01-19 | Optional | WHERE build với feature `rawler` (chỉ dev/CI), hệ thống SHALL chạy backend `RawlerDecoder` song song để so sánh mosaic/metadata (A/B); bản phát hành SHALL không chứa rawler. | ADR-004, IMP-RAW-004, BOM §16 #1 |
| REQ-P01-21 | Ubiquitous | Với DNG, `DngColor` SHALL còn đọc `AnalogBalance`, `CameraCalibration1/2`, `ProfileHueSatMap1/2` và `BaselineExposureOffset` (thiếu ⇒ `None`/mặc định trung tính), và `RawImage` SHALL có `linear: Option<Arc<[u16]>>` (3 kênh) cùng biến thể `Cfa::None` cho DNG LinearRaw (không bị từ chối theo REQ-P01-03). | Q-P03-04, P04 ColorData, P03 |
| REQ-P01-20 | Ubiquitous | Hệ thống SHALL sinh `docs/09-user-guide` bảng "máy ảnh hỗ trợ" từ danh sách camera của LibRaw đã ghim + kết quả bộ test, và danh sách "không hỗ trợ đã biết" với thông báo i18n. | IMP-RAW-009 |

## 4. Tiêu chí chấp nhận
- **AC-P01-01** (REQ-P01-01, -02, -03) — Given bộ test "P01-core" (≥ 1 tệp/đầu định dạng trong TC-INT-RAW-001…009, tổng ≥ 40 tệp), When decode, Then mỗi tệp trả `RawImage` với kích thước active, CFA (X-Trans 6×6 cho X-T3/X-T4/X-H2/X-T50; Bayer cho GFX/ARW/CR3/NEF/RW2/ORF/DNG), black/white, WB khớp tệp kỳ vọng `expected/<file>.json` (sinh từ `decode_report` của F01 và duyệt tay); ≥ 95% tệp của bộ 200 RAW pass.
  - Kiểm chứng: TC-INT-RAW-001, -002, -004, -005, -006, -008, -009
- **AC-P01-02** (REQ-P01-02) — Given ảnh có margin (vd. Canon CR2 left_margin > 0), When decode, Then `mosaic[0]` bằng pixel `raw_image[top_margin*raw_pitch + left_margin]` và `cfa.color_at(0,0)` khớp màu thực tế (kiểm bằng ảnh có mảng màu đặc).
  - Kiểm chứng: TC-UNIT-RAW-005
- **AC-P01-03** (REQ-P01-04, -05) — Given 20 tệp 24MP của 7 hãng, When `embedded_preview(max_edge=2560)`, Then trả JPEG trong ≤ 120 ms p95 (Tier B, SSD), orientation đúng (so ảnh tham chiếu), không cấp phát mosaic (peak RAM tăng ≤ 64 MB); tệp không có preview → `Ok(None)`.
  - Kiểm chứng: TC-INT-RAW-010, TC-PERF-RAW-002
- **AC-P01-04** (REQ-P01-06, -07) — Given tệp có IPTC caption "Đám cưới Hạnh – Huế" (UTF-8) và GPS, When đọc meta, Then ≥ 22 trường đúng giá trị kỳ vọng, chuỗi ở dạng NFC, ngày giờ có offset hoặc cờ `tzAssumed`.
  - Kiểm chứng: TC-UNIT-RAW-003, TC-INT-RAW-014, TC-INT-RAW-003
- **AC-P01-05** (REQ-P01-08) — Given tệp cắt cụt 50%, header hỏng (byte 0..512 ngẫu nhiên), 0 byte, JPEG đổi đuôi `.ARW`, When decode, Then trả lần lượt `Truncated|Corrupt`, `Corrupt`, `Corrupt`, `NotRaw{detected:"jpeg"}`; process không crash; mọi lỗi có message key vi/en.
  - Kiểm chứng: TC-INT-RAW-012, TC-INT-RAW-017
- **AC-P01-06** (REQ-P01-09) — Given bảng mọi mã lỗi LibRaw (`LIBRAW_*` âm + errno) và mọi biến thể `RawError`, When ánh xạ, Then mỗi biến thể có đúng 1 `ErrorCode` và key tồn tại trong `locales/vi.json` + `en.json`.
  - Kiểm chứng: TC-UNIT-RAW-004
- **AC-P01-07** (REQ-P01-10) — Given tệp DNG giả mạo khai báo 100 000 × 100 000 px, When decode, Then trả `Limit{kind:"pixels"}` trong ≤ 50 ms, RSS tăng ≤ 32 MB. Given GFX100S II (102MP), When decode, Then thành công, peak RAM decode ≤ 1,2 GB.
  - Kiểm chứng: TC-UNIT-RAW-006, TC-INT-RAW-002, TC-INT-RAW-016
- **AC-P01-08** (REQ-P01-11) — Given decode CR3 61MP đang chạy, When hủy token ở t=100 ms, Then trả `Cancelled` trong ≤ 100 ms sau khi hủy và không rò bộ nhớ (đếm allocator).
  - Kiểm chứng: TC-UNIT-RAW-007
- **AC-P01-09** (REQ-P01-12, -13, -14) — Given tệp `\\?\D:\Ảnh cưới\…(>260 ký tự)…\Chị Hạnh.RAF` và tệp trên share SMB, When decode, Then thành công; hash tệp gốc + mtime không đổi; với share, nguồn là `Buffered`; rút mạng giữa chừng → `Io` lỗi có kiểm soát, không crash.
  - Kiểm chứng: TC-INT-IO-005, TC-INT-IO-003, TC-INT-IO-004, TC-UNIT-IO-003
- **AC-P01-10** (REQ-P01-15) — Given 4 tệp khác hãng, When decode đồng thời 4 luồng × 25 lần, Then blake3(mosaic) bằng decode tuần tự, không crash/race (chạy dưới ASan job Linux).
  - Kiểm chứng: TC-INT-RAW-015
- **AC-P01-11** (REQ-P01-16) — Given cùng tệp trên Windows và Linux, đổi tên/di chuyển, When tính `fast_hash`, Then bằng nhau; Given sửa 1 byte trong 64 KB đầu, Then khác.
  - Kiểm chứng: TC-UNIT-RAW-008
- **AC-P01-12** (REQ-P01-18) — Given 4 fuzz target, When chạy nightly 10 phút/target và weekly 1 giờ/target (ASan), Then 0 crash/timeout/OOM mới; NFR-032 "10 000 mẫu" đạt qua corpus regression ≥ 10 000 đầu vào chạy mỗi PR ở chế độ replay (≤ 3 phút).
  - Kiểm chứng: TC-UNIT-RAW-010, -011, -012, -013
- **AC-P01-13** (REQ-P01-19) — Given build `--features rawler` trên CI, When chạy A/B trên bộ P01-core, Then báo cáo `ab-report.json` liệt kê khác biệt kích thước/black/white/CFA/mosaic; `cargo tree -e features` của bản release không chứa `rawler`.
  - Kiểm chứng: TC-INT-RAW-013, TC-INT-RAW-011 (xem Q-P01-04)
- **AC-P01-14** (REQ-P01-01, NFR-001/002) — Given Tier B, When decode (open+unpack+copy active) 24MP ARW/CR3/NEF, Then ≤ 300 ms p95; RAF X-Trans 26MP ≤ 400 ms p95; 61MP ARW ≤ 700 ms p95.
  - Kiểm chứng: TC-PERF-RAW-001
- **AC-P01-15** (REQ-P01-17) — Given decode tệp có GPS + serial + đường dẫn tiếng Việt, When kiểm log, Then có span `decode` với `format`, `ms`, `mp` và không có GPS/serial/tên tệp gốc.
  - Kiểm chứng: TC-UNIT-RAW-009
- **AC-P01-17** (REQ-P01-21) — Given fixture DNG nhỏ có AnalogBalance, CameraCalibration1/2, ProfileHueSatMap1/2, BaselineExposureOffset và fixture DNG LinearRaw 3 kênh, When decode, Then các trường đọc đúng giá trị (sai số 1e-6), thiếu tag ⇒ `None`; LinearRaw ⇒ `cfa == Cfa::None`, `linear.len() == 3·w·h`, `mosaic` rỗng.
  - Kiểm chứng: TC-UNIT-RAW-016
- **AC-P01-16** (REQ-P01-20) — Given máy ảnh trong danh sách "không hỗ trợ đã biết" (vd. NEF HE* nếu LibRaw ghim chưa hỗ trợ), When mở, Then UI hiển thị `common.error.decode_unsupported_camera` với `{make, model}` vi/en và gợi ý chuyển DNG.
  - Kiểm chứng: TC-INT-RAW-007, TC-INT-RAW-011

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Decode 24MP (open+unpack+copy active) | ≤ 300 ms p95 Tier B (góp phần NFR-001 < 1,5 s) | criterion, bộ 20 tệp | TC-PERF-RAW-001 |
| Decode RAF X-Trans 26MP | ≤ 400 ms p95 | criterion | TC-PERF-RAW-001 |
| Decode 61MP | ≤ 700 ms p95 (góp phần NFR-002 < 2,5 s) | criterion | TC-PERF-RAW-001 |
| Embedded preview 24MP (tách bytes) | ≤ 120 ms p95 (IMP-RAW-003); hiển thị ≤ 300 ms (NFR-003) | criterion + e2e | TC-PERF-RAW-002 |
| Throughput embedded preview (thumbnail) | ≥ 150 ảnh/s, 8 luồng, SSD NVMe, cache OS ấm (PERF-10) | bench | TC-PERF-RAW-003 |
| Metadata-only (không unpack) | ≤ 15 ms p95 | criterion | TC-PERF-RAW-003 |
| RAM decode tạm thời | ≤ 1,15 × kích thước mosaic + 64 MB; 102MP ≤ 1,2 GB | allocator đếm + working set | TC-PERF-RAW-004, TC-INT-RAW-016 |
| Hủy decode | ≤ 100 ms | unit | TC-UNIT-RAW-007 |
| Fuzz | 0 crash mới; replay corpus ≥ 10 000 mẫu mỗi PR | cargo-fuzz | TC-UNIT-RAW-010…013 |
| Độ chính xác màu | Không áp dụng trực tiếp (P01 không biến đổi màu); mosaic **bit-identical** giữa Win/Linux cùng phiên bản LibRaw | blake3 | TC-INT-RAW-015 |

## 6. UX, i18n, tooltip, hướng dẫn
- P01 không thêm control UI. Key lỗi dùng `common.error.decode_unsupported_camera`, `common.error.decode_corrupt`, `common.error.decode_limit` (SPEC-F04, đã có trong error-codes.json) — bổ sung `common.error.decode_not_raw` (đề xuất; hoặc ánh xạ `NotRaw` → router non-RAW, không hiện lỗi nếu codec khác đọc được).
- Panel Info (U0x) hiển thị nhãn trường metadata: key `library.info.<field>.label` (thuộc spec UI; P01 chỉ cung cấp `fieldId` ổn định trong `raw-meta.schema.json`).
- Hướng dẫn: `docs/09-user-guide/12-cau-hoi-thuong-gap#may-anh-khong-ho-tro` (Content bổ sung) + bảng máy ảnh hỗ trợ sinh tự động (REQ-P01-20).

## 7. Dữ liệu & hợp đồng
- `contracts/raw_types.rs` — trait `RawDecoder`, `RawSource`, `RawImage`, `Cfa`, `ColorData`, `ImageMeta`, `EmbeddedPreview`, `DecodeLimits`, `RawError` + ánh xạ `ErrorCode`.
- `contracts/raw-meta.schema.json` — JSON Schema 2020-12 của `ImageMeta` (payload `lib_get_metadata`, phần `meta` của `dev_open_image`).
- `contracts/libraw-sys-surface.md` — các hàm/struct LibRaw P01 cần (mở rộng allowlist F01), quy ước an toàn FFI.
- `contracts/fuzz-targets.md` — 4 target, dictionary, corpus, ngân sách CI.
- IPC (SPEC-F04): P01 không thêm command mới; cấp dữ liệu cho `lib_get_metadata`, `lib_get_thumbnail` (U02), `dev_open_image.meta/previewInit` (P02/U0x).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F01 (literaw-raw-sys, bản LibRaw ghim, DLL), SPEC-F04 (ErrorCode), SPEC-F06 (span, redaction). Tiêu thụ: P02 (node N00 source), P03 (mosaic/CFA), P04 (ma trận), U02 (thumbnail/meta), P13 (`fast_hash`).
- RISK-001 (build LibRaw Windows) — kế thừa từ F01; nếu No-Go → rawler DLL (BOM §16 #1 dự phòng).
- Rủi ro bảo mật: LibRaw C++ trong cùng process (NFR-040 yêu cầu tách process/thread) → giảm thiểu bằng fuzz + giới hạn + crash handler F06; tách process ở v1.1 (Q-P01-03).
- Rủi ro hiệu năng thumbnail: `open_buffer` trên toàn tệp vs đọc một phần → dùng mmap để OS chỉ nạp trang cần (Q-P01-02).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P01-01 — "7 hãng" chưa được định nghĩa ở đâu; FR-001 ghi "bộ test 200 RAW của **5** hãng" và liệt kê 7 định dạng-hãng. Spec chọn: Fujifilm, Sony, Canon, Nikon, Panasonic, OM System/Olympus, DNG (tính DNG là 1 "hãng"). Cần sửa FR-001 qua CHG. — PM + BA — trước Review → **Chốt 2026-12-17:** 7 định dạng-hãng = Fujifilm, Sony, Canon, Nikon, Panasonic, OM System/Olympus, DNG (DNG tính 1 hãng); FR-001 sửa thành 7 qua CHG (follow-up).
- [x] Q-P01-02 — ADR-004 "chỉ dùng `open_buffer/unpack`": spec cần thêm `unpack_thumb`, progress/memerror/dataerror handler, `adjust_sizes_info_only` (xem `libraw-sys-surface.md`) và memory-map để đạt PERF-10 (≥ 150 ảnh/s) — trong khi IMP-IO-005 chỉ yêu cầu 1 000 thumb ≤ 40 s (= 25 ảnh/s). Cần ADR-004 làm rõ + thống nhất số PERF-10/IMP-IO-005. `memmap2` (MIT/Apache) chưa có trong BOM §16. — Tech Lead — S1 → **Chốt 2026-12-17:** Theo đề xuất: dùng `open_buffer/unpack/unpack_thumb` + handler + `adjust_sizes_info_only` + `memmap2` (MIT/Apache, thêm BOM §16); ngân sách thống nhất theo DEC-024 (PERF-10 ≥150 ảnh/s ảnh nhúng, IMP-IO-005 sửa theo). Đo page-fault/`mincore` thành mục xác minh V-P01-Q02 (T-P01-08).
- [x] Q-P01-03 — **Xung đột NFR-040** ("Parser RAW chạy trong tiến trình/thread riêng") với kiến trúc single-process (01_ARCH §6.4; worker process ở v1.1). Spec MVP: thread riêng (cpu-pool) + fuzz + crash handler; đề xuất sửa NFR-040 thành "thread riêng ở MVP, process riêng ở v1.1". — Tech Lead + Security — trước Review → **Chốt 2026-12-17:** Theo đề xuất: MVP thread riêng (cpu-pool) + fuzz + crash handler; NFR-040 sửa thành "thread riêng ở MVP, process riêng ở v1.1" (follow-up).
- [x] Q-P01-04 — **Xung đột ADR-004/BOM**: TC-INT-RAW-011 yêu cầu "fallback `rawler`" trong sản phẩm khi LibRaw không hỗ trợ, nhưng ADR-004 + BOM #1 giới hạn rawler là dev-test (LGPL + link tĩnh Rust). Spec: không ship rawler; TC-INT-RAW-011 đổi kỳ vọng thành "thông báo i18n + gợi ý DNG" cho đến khi có rawler DLL tách riêng. — Tech Lead + Legal — S1 → **Chốt 2026-12-17:** Không ship rawler; TC-INT-RAW-011 đổi thành thông báo i18n + gợi ý DNG khi LibRaw không hỗ trợ (follow-up sửa TC).
- [x] Q-P01-05 — ADR-004 tự mâu thuẫn "build tĩnh" vs "DLL động" (đã nêu ở F01 Q1); P01 giả định DLL động theo REQ-F01-04/BOM #1. Chờ ADR-011 (đề xuất). — Tech Lead — S1 → **Chốt 2026-12-17:** P01 dùng LibRaw DLL động (LGPL), theo REQ-F01-04/BOM #1; ADR-004 cần sửa thống nhất DLL động (follow-up).
- [x] Q-P01-06 — Ngân sách preview nhúng: IMP-RAW-003 ≤ 120 ms, TC-INT-RAW-010 < 150 ms, 01_ARCH "≈ 100–200 ms", NFR-003/PERF-02 < 300 ms (hiển thị). Spec chọn 120 ms (tách) / 300 ms (hiển thị); cần thống nhất trong 08-qa. — QA — S1 → **Chốt 2026-12-17:** 120 ms (tách preview nhúng) / 300 ms (hiển thị, PERF-02); IMP-RAW-003 giữ 120 ms, TC-INT-RAW-010 sửa về 120 ms (follow-up 08-qa).
- [x] Q-P01-07 — FR-002 (JPEG/TIFF/PNG/HEIC/WebP) + IMP-RAW-005/006 không có SPEC sở hữu trong 04_SPEC_MAP; TC-INT-RAW-018 nằm trong nhóm RAW. Đề xuất SPEC mới (vd. P14 "Non-RAW codecs") hoặc mở rộng P01 v0.2. — PM + Tech Lead — S1 → **Chốt 2026-12-17:** Tạo SPEC-P14 "Non-RAW codecs" (FR-002, IMP-RAW-005/006, TC-INT-RAW-018); P01 chỉ giữ RAW (follow-up thêm vào 04_SPEC_MAP).
- [x] Q-P01-08 — Lưu `serial` thân máy/ống kính trong `ImageMeta`: là dữ liệu có thể định danh (Luật 91/2025). Spec: đọc nhưng chỉ hiển thị khi người dùng bật, không bao giờ log, xóa khi export mặc định (P12). — Legal — trước Beta → **Chốt 2026-12-17:** Theo đề xuất: đọc `serial` nhưng chỉ hiển thị khi người dùng bật, không bao giờ log, xóa khi export mặc định (P12). Legal ký trước Beta như mục xác minh V-P01-Q08.
- [x] Q-P01-09 — Đọc trường maker-note (Fuji DR, film simulation) qua LibRaw `makernotes` hay `kamadak-exif`? Tùy phiên bản LibRaw ghim; cần xác nhận trên bộ test. — Core Engineer — S1 → **Chốt 2026-12-17:** Mặc định đọc maker-note qua LibRaw `makernotes`; `kamadak-exif` chỉ bổ sung trường LibRaw thiếu. Xác nhận trên bộ test thành mục xác minh V-P01-Q09.
