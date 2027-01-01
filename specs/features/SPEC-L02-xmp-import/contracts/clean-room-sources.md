# Nguồn clean-room cho importer `.xmp` — SPEC-L02

Status: Approved (CHG-0107) · Hiến chương Điều 9 · `13-open-source/03` §0 · playbook REA (REA-01, REA-02). Nhật ký nguồn R1/R2 thực tế được Legal ký duyệt trong T-L02-01 / T-L02-10 trước phát hành; golden so với bản xuất Lightroom chịu cổng BLK-005.

## 1. Nguyên tắc
1. Chỉ hiện thực **định dạng trao đổi công khai** (XMP/RDF) và **hành vi quan sát được** của slider; không tái tạo thuật toán xử lý ảnh độc quyền.
2. Người viết `xmp_map.toml` và người viết parser **không** đọc mã nguồn importer XMP của dự án khác có license không tương thích (darktable GPL, RawTherapee GPL); dự án permissive chỉ đọc tài liệu, không chép.
3. Không dùng Adobe XMP Toolkit SDK, DNG SDK hay bất kỳ binary nào của Adobe trong build/test; dùng parser XML Rust (`quick-xml`, MIT) với DTD tắt trong `crates/literaw-preset`.
4. Không giải mã, không dịch ngược, không trích xuất `crs:RGBTable`, `crs:Table_*`, `crs:LookTable`, profile `.dcp` — kể cả khi kỹ thuật cho phép (DEC-094).
5. Mọi giá trị trong `transform` khác `id` phải có dòng nhật ký §4.

## 2. Nguồn được phép
| Mã | Nguồn | Dùng cho |
|---|---|---|
| S1 | Đặc tả XMP công khai (ISO 16684-1; XMP Specification Part 1–3) | cú pháp RDF/XML, kiểu Seq/Alt/Bag, Real/Integer |
| S2 | Đặc tả DNG công khai | khái niệm temperature/tint, tên trường phổ biến |
| S3 | Trang trợ giúp/hướng dẫn người dùng công khai của Lightroom/ACR | khoảng slider, ý nghĩa hành vi |
| R1 | Tệp `.xmp` do nhóm tự tạo bằng phần mềm có bản quyền hợp lệ, chỉnh từng slider một (REA-01) | tên trường, định dạng giá trị, cách mã hóa |
| R2 | Đo hộp đen: render ảnh thử (thang xám, ColorChecker tổng hợp) với từng giá trị slider, fit đường cong (REA-02) | hệ số transform approx (`tint_table`, `IncrementalTemperature`, `GrainFrequency`) |

## 3. Nguồn bị cấm
- Mã nguồn/SDK độc quyền; binary dịch ngược; tài liệu nội bộ rò rỉ.
- Preset/profile thương mại của bên thứ ba làm dữ liệu kiểm thử trong repo (chỉ dùng tệp tự tạo; preset mua của người dùng chỉ kiểm tại máy QA, không commit).
- Bản xuất Lightroom trong golden **cho tới khi** Legal xác nhận bằng văn bản theo BLK-005 (CHG-0107 Q6); khi chưa có xác nhận, `TC-GOLD-XMP-001` đánh dấu `skipped(license)` và dùng đánh giá thị giác nội bộ.

## 4. Nhật ký nguồn cho transform (điền thực đo trong T-L02-01 / verification)
| crs | Transform | Nguồn | Người đo | Ngày | Bằng chứng |
|---|---|---|---|---|---|
| `Tint` | `piecewise_linear` đồng nhất `[ƯỚC LƯỢNG]` (hiệu chỉnh ColorChecker, Q4/Q-P05-05) | S3, R2 | | | `testdata/rea/tint_table.csv` |
| `IncrementalTemperature` | ×(−3) mired `[ƯỚC LƯỢNG]` | R2 | | | `testdata/rea/incr_temp.csv` |
| `GrainFrequency` | 100 − v `[ƯỚC LƯỢNG]` | R2 | | | `testdata/rea/grain_freq.csv` |
| `ParametricShadowSplit` / `MidtoneSplit` / `HighlightSplit` | ÷100 | S3, R1 | | | |
| `PostCropVignetteStyle` | nhận diện giá trị 1/2/3 (v1 cố định exposure, không ghi path đích — Q9) | R1 | | | |

## 5. Kiểm tra tự động (TC-UNIT-XMP-007)
- Mỗi `entry` có `source` ⊆ {S1, S2, S3, R1, R2}; `transform` ≠ `id` ⇒ có dòng nhật ký §4.
- `cargo deny` không có crate nào chứa "adobe"/"xmp-toolkit"/"dng-sdk"; `resources/` không có tệp `.dcp`, `.lrtemplate`, `.xmp` ngoài `testdata/xmp/` tự tạo (có `README.md` ghi người tạo).
