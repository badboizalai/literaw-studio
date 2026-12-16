---
id: PLAN-P01
spec: SPEC-P01
status: Draft
version: 0.1
---

# Kế hoạch kỹ thuật — SPEC-P01

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 1.1 Non-destructive | Mở tệp gốc chỉ-đọc (`OpenOptions::read(true)` + `FILE_SHARE_READ\|FILE_SHARE_DELETE`); test TC-UNIT-IO-003 kiểm không có `write(true)`. |
| 1.4 Không lộ đường dẫn/PII | Span `decode` dùng `PathField` (F06); không log GPS/serial/artist. |
| 3.x Hiệu năng có ngân sách | Bảng §5 spec; bench criterion trong CI nightly. |
| 8.x License | LibRaw DLL động (LGPL-2.1/CDDL), rawler chỉ dev feature, `kamadak-exif` BSD-2; `cargo deny` gate. |
| 12.1 Không crash | Mọi lời gọi FFI qua lớp `ffi_call!` kiểm mã trả, không panic xuyên FFI (`extern "C"` callback bọc `catch_unwind`), giới hạn tài nguyên trước khi cấp phát; fuzz. |
| 13 SDD | Spec → contracts → test trước → code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-core/src/raw.rs         # trait RawDecoder, RawImage, Cfa, ImageMeta, RawError (không phụ thuộc FFI)
crates/literaw-raw/                    # backend LibRaw an toàn
  src/lib.rs        # LibRawDecoder: impl RawDecoder
  src/handle.rs     # RAII LibRawHandle (init/recycle/close), !Sync, Send
  src/source.rs     # RawSource: Mmap | Buffered; sniff magic; đọc chỉ-đọc; long path
  src/cfa.rs        # chuẩn hóa CFA Bayer/X-Trans + dịch pha theo margin
  src/color.rs      # black (cblack), white, WB, cam_xyz, DNG tags
  src/meta.rs       # gộp LibRaw iparams/other/lens + kamadak-exif + IPTC + XMP
  src/iptc.rs       # parser IIM tối thiểu (record 2), giới hạn độ dài
  src/xmp.rs        # quick-xml, chỉ đọc vài thuộc tính (Rating, Label), cấm DTD
  src/preview.rs    # chọn & tách preview nhúng
  src/limits.rs     # DecodeLimits, ước tính bộ nhớ
  src/error.rs      # RawError <- LibRaw code; map -> ErrorCode (qua literaw-core)
  src/hash.rs       # fast_hash
  src/rawler_ab.rs  # #[cfg(feature="rawler")] — dev-only
  fuzz/             # cargo-fuzz targets (xem contracts/fuzz-targets.md)
  benches/decode.rs
  tests/            # integration theo hãng (đọc literaw-testkit)
crates/literaw-testkit/raw/             # manifest bộ test (đường dẫn tới tệp tải từ raw.pixls.us), expected/*.json
tools/camera-matrix/                    # sinh bảng hỗ trợ máy ảnh (REQ-P01-20)
```

### 2.2 Luồng decode
1. `RawSource::open(path, limits)`:
   - Chuẩn hóa `\\?\` cho đường dẫn > 260 (dùng `std::path` + `dunce` không cần; tự thêm tiền tố khi `len > 240`).
   - `GetDriveTypeW` (Windows) / `statfs` (Linux): FIXED → `memmap2::Mmap` chỉ-đọc; REMOTE/REMOVABLE/CDROM hoặc thuộc tính `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` (OneDrive placeholder) → đọc vào `Vec<u8>` theo khối 4 MB, kiểm token hủy giữa các khối.
   - Kiểm kích thước tệp: 0 → `Corrupt{reason:"empty"}`; > `limits.max_file_bytes` (1 GB) → `Limit{kind:"file"}`.
   - `sniff(&bytes[..64])`: nhận diện TIFF-based (II*/MM*), `FUJIFILMCCD-RAW`, CR3 (`ftypcrx`), ORF (`IIRO`/`IIRS`/`MMOR`), RW2 (`IIU\0`), JPEG/PNG/HEIF/WebP → `NotRaw{detected}`.
2. `LibRawHandle::new()` → `libraw_init(LIBRAW_OPIONS_NO_DATAERR_CALLBACK=0)`; đặt `rawparams.max_raw_memory_mb = limits.max_mem_mb`; đăng ký `memerror`, `dataerror`, `progress` handler (callback `extern "C"` → `catch_unwind` → ghi cờ vào context; progress trả `1` để hủy khi token bị hủy hoặc quá `max_time`).
3. `libraw_open_buffer(ptr, len)` → kiểm mã; đọc `sizes` (raw_width/height, width/height, margins), `idata` (make/model, filters, colors, xtrans), kiểm giới hạn pixel **trước** `unpack`.
4. `libraw_unpack()` → `rawdata.raw_image` (u16, Bayer/X-Trans 1 kênh). Từ chối `color4_image/color3_image/float_image` (CFA khác/HDR float DNG) → `Unsupported{reason}` (Q mở cho float DNG ở v1).
5. Copy vùng active vào `Vec<u16>` (rayon theo dải hàng, `raw_pitch` theo byte) — đây là copy duy nhất; sau đó `libraw_recycle`.
6. `Cfa::from_libraw(handle)`: **không** tự suy pha từ `filters`/`xtrans` + margin; luôn tính lại bằng `libraw_COLOR(lr, row, col)` (LibRaw định nghĩa trên tọa độ vùng hiển thị, đã tính margin) trên lưới 2×2 (Bayer) hoặc 6×6 (X-Trans, `filters == 9`) tại gốc vùng active. Màu thứ 4 (G2 = 3) gộp về G = 1. Kiểm bằng ảnh mảng màu đặc từng hãng (TC-UNIT-RAW-005).
7. `ColorData`: `black_per_cfa[c] = black + cblack[c] + pattern(cblack[4], cblack[5], cblack[6..])` tính theo vị trí CFA (Bayer 2×2 → 4 giá trị; X-Trans → 36 giá trị); `white = maximum` (ưu tiên `linear_max` nếu > 0); `wb_as_shot = cam_mul / cam_mul[G]` (fallback `pre_mul`); `cam_to_xyz` = 3 hàng đầu `cam_xyz`; DNG: `dng_color[0..1]` (illuminant, colormatrix, forwardmatrix), `dng_levels.asshotneutral`, `baseline_exposure`.
8. `ImageMeta` (§2.3); `span decode{format, ms, mp}`.

### 2.3 Metadata
- Nguồn chính: LibRaw `idata`, `other` (iso, shutter, aperture, focal, timestamp, gpsdata, artist, desc), `lens` (`Lens`, `LensMake`, `MinFocal`, `MaxFocal`, `MaxAp4MinFocal`, `FocalLengthIn35mmFormat`), `shootinginfo`, `makernotes.fuji` (DR, film mode — Q-P01-09).
- Bổ sung `kamadak-exif` (BSD-2) đọc IFD0/Exif/GPS từ buffer cho trường LibRaw không có: `OffsetTimeOriginal`, `ExposureBiasValue`, `MeteringMode`, `Flash`, `WhiteBalance`, `BodySerialNumber`, `LensSerialNumber`, `Copyright`, chuỗi UTF-8 `XPTitle` bỏ qua. CR3 (ISOBMFF): LibRaw cung cấp; kamadak-exif chỉ áp cho TIFF-based.
- IPTC IIM: lấy từ tag TIFF 33723 hoặc Photoshop IRB 0x0404; parser riêng ≤ 200 dòng: record 2 dataset 5/25/80/90/101/120; giới hạn 64 KB tổng, 2 000 byte/trường; charset `1:90` = `ESC % G` → UTF-8, ngược lại thử UTF-8 hợp lệ rồi Latin-1; NFC bằng `unicode-normalization`.
- XMP: tag 700 hoặc UUID box CR3; `quick-xml` với tắt DTD/entity (giống TC-UNIT-PRESET-014), chỉ đọc `xmp:Rating`, `xmp:Label`, `dc:subject`, `photoshop:City/Country`; giới hạn 1 MB.
- Thời gian: `DateTimeOriginal` + `OffsetTimeOriginal` → `OffsetDateTime`; không có offset → `tz_assumed: "local"`; LibRaw `timestamp` chỉ dự phòng.
- Ưu tiên khi xung đột: EXIF chuẩn > LibRaw (đã giải mã makernote) > XMP; ghi `source` mỗi trường ở debug log.

### 2.4 Embedded preview
- `libraw_open_buffer` → `thumbs_list` (LibRaw ≥ 0.21) liệt kê các thumbnail (format, w, h, offset, length) → chọn ứng viên JPEG có cạnh dài lớn nhất ≤ `max_edge` (nếu không có → lớn nhất); `libraw_unpack_thumb_ex(lr, idx)`.
- JPEG (`LIBRAW_THUMBNAIL_JPEG`): trả nguyên bytes (Arc<[u8]>) + kích thước đọc từ SOF (không decode). Bitmap (`LIBRAW_THUMBNAIL_BITMAP`): mã hóa JPEG q90 bằng `turbojpeg` (BOM #5) — chỉ vài model cũ.
- Orientation: lấy từ `sizes.flip` (LibRaw) → EXIF 1–8 (bảng chuyển `flip` 0/3/5/6 → 1/3/8/6, TC-UNIT-RAW-001); preview của một số hãng đã xoay sẵn → bảng ngoại lệ theo make (Fujifilm/Nikon preview không xoay; kiểm bằng ảnh test dọc).
- Kiểm hợp lệ: SOI `FFD8`, EOI trong 64 KB cuối, kích thước ≥ 160 px; không hợp lệ → `Ok(None)`.
- Thumbnail throughput: mmap nghĩa là `open_buffer` chỉ chạm trang header + IFD + vùng preview (OS đọc ~0,3–2 MB/ảnh thay vì 25–60 MB) → mục tiêu ≥ 150 ảnh/s với 8 luồng. Phương án dự phòng nếu LibRaw đọc tuần tự toàn buffer khi `open_buffer` (cần đo trong T-P01-08): tự parse TIFF IFD/CR3 box tối thiểu để lấy offset preview (Q-P01-02).

### 2.5 Giới hạn & hủy
- `DecodeLimits { max_pixels: 250_000_000, max_edge: 32_768, max_mem_mb: min(2048, 0.4·RAM), max_file_bytes: 1<<30, max_time: 20s, max_meta_bytes: 2 MB }`.
- Ước tính bộ nhớ = `raw_width·raw_height·2` (LibRaw) + `width·height·2` (copy active) + 64 MB → so với `max_mem_mb` trước `unpack`.
- `progress` callback được LibRaw gọi theo giai đoạn (open, unpack từng dải với một số decoder). Với decoder không gọi callback thường xuyên (vd. CR3 crx), hủy có thể trễ → bọc decode trong `cpu-pool` và trả `Cancelled` ngay cho caller, phần còn lại chạy xong rồi bị bỏ (đo trễ thực tế, AC-P01-08).
- `memerror` → `Oom`; `dataerror` → đếm, > 0 → `Corrupt{partial:true}` nếu `unpack` vẫn thành công (ảnh có thể có sọc) — ghi `warn`, vẫn trả ảnh với cờ `partial`.

### 2.6 Lỗi
`RawError` (contracts/raw_types.rs): `NotFound`, `Permission`, `Io{kind}`, `NotRaw{detected}`, `Unsupported{make, model, reason}`, `Corrupt{reason, partial}`, `Truncated`, `Limit{kind}`, `Oom`, `Cancelled`, `Internal{code}`. Ánh xạ mã LibRaw: `LIBRAW_FILE_UNSUPPORTED (-2)` → `Unsupported` (nếu đã đọc được make/model) hoặc `NotRaw`; `LIBRAW_REQUEST_FOR_NONEXISTENT_IMAGE (-3)`/`OUT_OF_ORDER_CALL (-4)` → `Internal`; `NO_THUMBNAIL (-5)` → `Ok(None)`; `UNSUPPORTED_THUMBNAIL (-6)` → `Ok(None)`; `INPUT_CLOSED (-7)` → `Io`; `NOT_IMPLEMENTED (-8)` → `Unsupported`; `UNSUFFICIENT_MEMORY (-100007)` → `Oom`; `DATA_ERROR (-100008)` → `Corrupt`; `IO_ERROR (-100009)` → `Io`/`Truncated` (nếu offset ≥ len); `CANCELLED_BY_CALLBACK (-100010)` → `Cancelled` (hoặc `Limit{time}`); `BAD_CROP (-100011)` → `Corrupt`; `TOO_BIG (-100012)` → `Limit{kind:"pixels"}`; `MEMPOOL_OVERFLOW (-100013)` → `Limit{kind:"memory"}`. Mã chưa biết → `Internal{code}` + `warn`.

### 2.7 Phương án đã cân nhắc
| Phương án | Lý do không chọn |
|---|---|
| `libraw_open_wfile` (đọc tệp bằng LibRaw) | Kiểm soát kém việc đọc ổ mạng/hủy; ADR-004 chọn `open_buffer`; mmap đạt cùng lợi ích đọc lười. Giữ làm dự phòng nếu mmap gặp vấn đề. |
| `dcraw_process` để có ảnh RGB nhanh | Trái ADR-004; màu/demosaic phải do GPU của ta (P03/P04). Chỉ dùng ở test golden tham chiếu (P03). |
| rawler làm backend chính | LGPL + link tĩnh Rust; độ phủ thấp hơn (ADR-004, BOM #1). Feature dev-only. |
| `rexiv2`/exiv2 cho metadata | GPL-2 (exiv2) → cấm (Constitution 8.2). |
| `little_exif` để đọc | Chủ yếu để ghi (P12); `kamadak-exif` đọc đủ. |

## 3. Crates (BOM §16)
| Crate | Phiên bản | License | BOM | Ghi chú |
|---|---|---|---|---|
| `literaw-raw-sys` (LibRaw ghim F01) | nội bộ | LibRaw LGPL-2.1/CDDL-1.0 (DLL) | #1 | Mở rộng allowlist (contracts/libraw-sys-surface.md) |
| `kamadak-exif` | 0.6.x | BSD-2-Clause | #2 | Đọc EXIF TIFF-based |
| `quick-xml` | 0.37+ | MIT | #16 | XMP, tắt DTD |
| `turbojpeg` | 1.x | MIT (lib libjpeg-turbo BSD/IJG/zlib) | #5 | Chỉ khi thumbnail bitmap |
| `blake3` | 1.x | CC0/Apache-2.0 | ngoài BOM (Q chung với P02/F06) | fast_hash |
| `memmap2` | 0.9.x | MIT/Apache-2.0 | **ngoài BOM** (Q-P01-02) | mmap chỉ-đọc |
| `unicode-normalization` | 0.1.x | MIT/Apache-2.0 | ngoài BOM | NFC |
| `time` | 0.3.x | MIT/Apache-2.0 | ngoài BOM | OffsetDateTime |
| `rayon` | 1.x | MIT/Apache-2.0 | ngoài BOM (#6 nhắc "CPU path (rayon)") | copy active song song |
| `thiserror` | 2.x | MIT/Apache-2.0 | ngoài BOM | RawError |
| `rawler` | 0.8.0 | LGPL-2.1 | #1 (dự phòng/dev-test) | `optional = true`, feature `rawler`, `cargo deny` chặn trong profile release |
| Dev: `cargo-fuzz`/`libfuzzer-sys`, `arbitrary`, `criterion`, `proptest`, `insta` | — | MIT/Apache | #17 | |

## 4. Contracts
- `contracts/raw_types.rs` (API Rust), `contracts/raw-meta.schema.json` (ImageMeta), `contracts/libraw-sys-surface.md` (bề mặt FFI), `contracts/fuzz-targets.md` (fuzz).
- TS sinh bởi specta (F04): `ImageMeta`, `ExposureInfo`, `LensInfo`, `GpsInfo`, `IptcInfo` — tên trường camelCase như schema.

## 5. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Orientation flip→EXIF; CFA pha theo margin; black pattern; map lỗi; IPTC charset; XMP an toàn; limits; cancel; fast_hash; redaction span | TC-UNIT-RAW-001, -003…-009 |
| Property (proptest) | `Cfa::color_at` tuần hoàn (chu kỳ 2/6), dịch pha `shift(dx,dy)` kết hợp; `fast_hash` phân biệt khi sửa byte vùng băm; parser IPTC không panic với bytes tùy ý | TC-UNIT-RAW-005, -008, -013 |
| Fuzz (cargo-fuzz) | 4 target; replay corpus mỗi PR; nightly 10 phút; weekly 1 giờ ASan (Linux) | TC-UNIT-RAW-010…013 |
| Integration theo hãng | Bộ P01-core ≥ 40 tệp (raw.pixls.us CC0 + tự chụp), `expected/*.json` snapshot (insta) | TC-INT-RAW-001…009, -012, -014…-017 |
| Golden | Không có ảnh golden ở P01 (không biến đổi pixel); "golden" = blake3 mosaic + metadata JSON snapshot, đối chiếu Win/Linux | TC-INT-RAW-015, TC-INT-RAW-013 |
| A/B | rawler vs LibRaw (dev feature) | TC-INT-RAW-013 |
| Perf | criterion decode/preview/meta; bench throughput 8 luồng; RAM | TC-PERF-RAW-001…004 |
| Non-destructive | hash + mtime tệp gốc; audit OpenOptions | TC-UNIT-IO-003, TC-INT-IO-003 |

Dữ liệu test: tải bằng `tools/fetch-testdata` (manifest sha256, nguồn raw.pixls.us `data-unique` CC0, BOM #18) vào cache CI; **không commit RAW lớn**; tệp tự chụp của team ghi giấy phép nội bộ. Ảnh có người cần đồng ý (Constitution 1.x) — chỉ dùng ảnh không người hoặc có release.

## 6. Rollout
- Sprint 1 (theo spec map): T-P01-01…12 (decode + meta + preview + lỗi); fuzz cơ bản bật nightly.
- Sprint 2: perf tối ưu (mmap/throughput), A/B rawler, bảng máy ảnh, fuzz weekly ASan.
- Feature flag: không cần (core path). `rawler` = cargo feature dev-only.

## 7. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| LibRaw đọc toàn buffer khi `open_buffer` → thumbnail chậm | TB | Đo sớm (T-P01-08); dự phòng tự parse offset preview |
| Sai pha CFA khi có margin/crop → màu sai toàn ảnh | Cao | Test mảng màu từng hãng; so với `libraw_COLOR` |
| CR3 crx không gọi progress → hủy trễ | TB | Bỏ kết quả, đo trễ, chấp nhận nền |
| mmap trên tệp bị cắt/xóa khi đang đọc → access violation | TB | Chỉ mmap ổ FIXED; Windows giữ handle (không cho truncate); `FILE_SHARE_DELETE` — tệp bị xóa vẫn đọc được |
| Lỗi bộ nhớ trong LibRaw (CVE) | Cao | Ghim bản vá, fuzz, crash handler F06, theo dõi advisory; v1.1 tách process |
| Metadata maker-note khác nhau theo bản LibRaw | Thấp | Snapshot theo phiên bản ghim |

## 3. Contracts — ánh xạ template
Xem mục «4. Contracts» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «5. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «6. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «7. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
