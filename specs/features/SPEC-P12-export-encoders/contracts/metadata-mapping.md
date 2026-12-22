# Ánh xạ metadata xuất (SPEC-P12)

| Mục | Nội dung |
|---|---|
| Liên quan | FR-146, BR-021, NFR-048, REQ-P12-10, REQ-P12-11, REQ-P12-22, `export_types.rs` (`MetadataWriter`) |
| Thư viện | đọc: kamadak-exif, quick-xml (BOM #2, #16); ghi: writer IFD tối thiểu (BOM #2 fallback; PNG `eXIf` qua crate `png`), XMP tự sinh (quick-xml) |
| Trạng thái | Approved (CHG-0021, CHG-0025) |

Ký hiệu: **G** = giữ từ nguồn, **V** = viết lại giá trị mới, **—** = bỏ.

## 1. EXIF
| Trường | `all` | `allExceptGps` (mặc định) | `copyrightOnly` | `none` |
|---|---|---|---|---|
| Make, Model, LensMake, LensModel | G | G | — | — |
| ExposureTime, FNumber, ISO, FocalLength, FocalLengthIn35mm, ExposureBias, ExposureProgram, MeteringMode, Flash, WhiteBalance | G | G | — | — |
| DateTimeOriginal, OffsetTimeOriginal, SubSecTimeOriginal | G | G | — | — |
| DateTime (IFD0) | V = DateTimeOriginal (không dùng thời điểm xuất — REQ-P12-22) | V | — | — |
| Artist, Copyright | G | G | G | — |
| ImageDescription, UserComment | G | G | — | — |
| Orientation | V = 1 | V = 1 | V = 1 | — |
| PixelXDimension, PixelYDimension, ImageWidth/Length (TIFF) | V = kích thước ra | V | V | — (TIFF vẫn có tag cấu trúc) |
| XResolution, YResolution, ResolutionUnit | V = DPI, inch | V | V | V (chỉ TIFF/JPEG JFIF density) |
| Software | V = "LiteRAW Studio <version>" | V | V | — |
| ColorSpace (ExifIFD) | V = 1 nếu sRGB, 0xFFFF khác | V | — | — |
| GPS IFD (mọi tag) | G | — | — | — |
| BodySerialNumber, LensSerialNumber, CameraOwnerName, ImageUniqueID | G | — (Q-P12-09 đã chốt: bỏ cả ở mặc định; Q-P01-08) | — | — |
| MakerNote | — | — | — | — |
| Thumbnail IFD1 | — | — | — | — |
| DocumentName, HostComputer, mọi trường chứa đường dẫn | — | — | — | — |

## 2. XMP (packet tối thiểu, UTF-8, không padding thời gian)
| Trường | `all` | `allExceptGps` | `copyrightOnly` | `none` |
|---|---|---|---|---|
| `xmp:Rating` (0–5), `xmp:Label` (tên màu tiếng Anh) | G (từ sidecar `meta`) | G | — | — |
| `dc:creator`, `dc:rights`, `xmpRights:Marked` | G | G | G | — |
| `xmp:CreatorTool` = "LiteRAW Studio <version>" | V | V | V | — |
| `exif:GPS*`, `Iptc4xmpCore:Location`, `photoshop:City/State/Country` | G | — | — | — |
| `crs:*` (Camera Raw), params LiteRAW, lịch sử | — | — | — | — |
| `xmpMM:*` (DocumentID, History) | — | — | — | — |

## 3. Vị trí theo định dạng
| Định dạng | EXIF | XMP | ICC |
|---|---|---|---|
| JPEG | APP1 `Exif\0\0` (≤ 64 KB; vượt → bỏ UserComment trước) | APP1 `http://ns.adobe.com/xap/1.0/\0` | APP2 `ICC_PROFILE\0` chia đoạn ≤ 65 519 byte, đánh số 1..n |
| TIFF | IFD0 + ExifIFD (+GPS IFD) | tag 700 | tag 34675 |
| PNG | chunk `eXIf` (crate `png`, `Info::exif_metadata`) | chunk `iTXt` `XML:com.adobe.xmp` | chunk `iCCP` (zlib) |
| AVIF | item `Exif` | item `mime` XMP | chỉ sRGB ở 1.0: không ICC, không box `colr` (sRGB ngầm định, CHG-0025) |

## 4. Quy tắc chung
- Thứ tự ghi cố định, không trường thời gian sinh lúc xuất → tệp tất định (REQ-P12-22).
- Chuỗi giữ từ nguồn được kiểm UTF-8/ASCII hợp lệ; không hợp lệ → bỏ trường.
- Không bao giờ thêm trường ngoài bảng này (REQ-P12-11); test đối chiếu danh sách cho phép.
