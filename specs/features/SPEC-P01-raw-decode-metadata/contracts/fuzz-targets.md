# Fuzz targets — SPEC-P01

Status: Draft · Công cụ: `cargo-fuzz` (libFuzzer) + `arbitrary` (BOM #17) · Vị trí: `crates/literaw-raw/fuzz/`

| Target | Đầu vào | Gọi | Bất biến kiểm (ngoài "không crash") | TC |
|---|---|---|---|---|
| `decode_full` | bytes tùy ý (≤ 8 MB) | `RawSource::from_bytes` → `LibRawDecoder::decode` với `DecodeLimits{max_pixels: 16M, max_time: 2s, max_mem_mb: 256}` | Ok ⇒ `mosaic.len() == w*h`, `black < white`, `orientation ∈ 1..=8`; Err ⇒ `to_error_code` không phải `E_UNKNOWN` trừ `Internal` | TC-UNIT-RAW-010 |
| `decode_meta_only` | bytes tùy ý | `metadata()` | Ok ⇒ `ImageMeta` serialize hợp lệ với `raw-meta.schema.json` | TC-UNIT-RAW-011 |
| `embedded_preview` | bytes tùy ý | `embedded_preview(max_edge=2560)` | Ok(Some) ⇒ bắt đầu `FFD8`, `width*height > 0` | TC-UNIT-RAW-012 |
| `exif_iptc_xmp` | `Arbitrary` struct {tiff_ifd bytes, iptc bytes, xmp string} | parser IPTC + XMP + kamadak-exif wrapper | không đọc entity ngoài; độ dài trường ≤ schema; NFC | TC-UNIT-RAW-013 |

## Corpus & dictionary
- Seed: 1 tệp nhỏ nhất mỗi định dạng (cắt về ≤ 2 MB bằng `tools/fuzz/shrink-raw` giữ header + IFD + preview), lấy từ raw.pixls.us `data-unique` (CC0, BOM #18); thêm tệp hỏng của TC-INT-RAW-012/017.
- Dictionary `raw.dict`: magic `II*\0`, `MM\0*`, `FUJIFILMCCD-RAW `, `ftypcrx `, `IIRO`, `IIU\0`, tag TIFF 0x0111/0x0117/0x014A/0x8769/0x8825/0xC612 (DNGVersion)/0x83BB (IPTC)/0x02BC (XMP), `ESC % G`.
- Corpus lưu ở repo riêng `literaw-fuzz-corpus` (LFS) hoặc artifact CI (không đưa RAW lớn vào repo chính); hồi quy: mọi crash → `fuzz/regressions/<target>/<sha>` (nhỏ, đã minimize).

## Ngân sách CI
| Job | Tần suất | Thời gian | Sanitizer | Máy |
|---|---|---|---|---|
| Replay corpus (≥ 10 000 đầu vào tổng, đáp ứng NFR-032) | mỗi PR chạm `literaw-raw*` | ≤ 3 phút | không | ENV-CI-LINUX |
| Fuzz ngắn | nightly | 10 phút/target | ASan | ENV-CI-LINUX |
| Fuzz dài | weekly | ≥ 1 giờ/target | ASan + `-rss_limit_mb=2048 -timeout=10` | ENV-CI-LINUX |
| Windows smoke | weekly | replay | không (MSVC ASan tùy chọn) | windows-latest |

LibRaw build cho fuzz: route Linux vendored của F01 với `-fsanitize=address,fuzzer-no-link` (F01 hiện chỉ có `LIBRAW_VENDOR_MODE=cmake|cc`; đề xuất thêm biến `LIBRAW_SANITIZE=address` cho route `cc`/`cmake` — CHG vào F01, xem T-P01-14).
Tiêu chí: 0 crash/timeout/leak mới 7 ngày trước release (01_TEST_STRATEGY §release gate).
