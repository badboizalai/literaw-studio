---
id: PLAN-L02
spec: SPEC-L02
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-L02 (Nhập preset `.xmp`)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Không mạng; preset không lưu đường dẫn; báo cáo sao chép không đường dẫn |
| 2 Không phá hủy | ✔ | Nhập tạo preset mới; không đụng ảnh; trùng id ⇒ hỏi |
| 3 Hiệu năng | ✔ | ≤ 20 ms/tệp; lô chạy job nền |
| 4 Chính xác màu | ✔ | Golden NFR-036 có điều kiện license; phân loại approx trung thực |
| 5 i18n | ✔ | Báo cáo qua key; tên `crs` là dữ liệu |
| 6 Tooltip | ✔ | Nút Nhập, badge, tab báo cáo |
| 7 Rào chắn | ✔ | WB/optics opt-in (L01); không thêm look ẩn |
| 8 License | ✔ | Không asset bên thứ ba; testdata tự tạo |
| 9 Clean-room | ✔ | `contracts/clean-room-sources.md`; không SDK/bảng nhị phân |
| 10 Test-first | ✔ | XMP-SET + bộ độc + fuzz trước code |
| 11 A11y | ✔ | Dialog tab bàn phím, bảng có header |
| 12 Ổn định | ✔ | Giới hạn byte/sâu/nút; DTD tắt; lỗi 1 tệp không dừng lô |

## 2. Thiết kế
### 2.1 Vị trí
- `crates/literaw-io/src/preset/xmp/` — `parse.rs` (quick-xml reader streaming, đếm sâu/nút, từ chối `DocType`/`Decl` encoding lạ; chuẩn hóa thuộc tính/phần tử thành `XmpDoc`), `map.rs` (nạp `xmp_map.toml` một lần — `include_str!` + validate lúc build test), `transform.rs`, `report.rs`, `export.rs` (cờ `xmp-export`).
- `resources/xmp/xmp_map.toml` — bảng thật; `testdata/xmp/` — XMP-SET tự tạo + bộ độc (có `README` nguồn).
- `crates/literaw-app/src/preset/xmp_commands.rs` — mở rộng `preset_import_file`, `preset_import_xmp_batch` (Job F04), `preset_export_xmp`.
- `ui/src/lib/preset/ImportReportDialog.svelte`.

### 2.2 Luồng
```mermaid
sequenceDiagram
  participant UI
  participant App as literaw-app
  participant X as io::preset::xmp
  participant L as io::preset (L01)
  UI->>App: preset_import_file(path .xmp)
  App->>X: read ≤ 1 MiB → parse(XmpDoc)
  X->>X: map(XmpDoc, XmpMap) → overlay + ImportReport
  X->>L: PresetFile{params, groups, provenance=import_xmp}
  L->>L: validate (schema P02, lớp preset) + kẹp
  L-->>App: preset_id + LoadReport
  App-->>UI: {preset_id, report = ImportReport ⊕ LoadReport}
```

### 2.3 Parser
- `quick_xml::Reader` với `trim_text`, không resolve entity (chỉ 5 entity XML chuẩn + tham chiếu số); gặp `Event::DocType` ⇒ lỗi `xmp_doctype`. Mã hóa: UTF-8 (BOM tùy chọn) hoặc UTF-16 có BOM → chuyển UTF-8 trước khi parse; khác ⇒ `xmp_encoding`.
- Theo dõi bảng namespace theo scope (`xmlns:*`), so URI `CRS_NS`; thuộc tính trên `rdf:Description` và phần tử con cùng được đưa vào `XmpDoc.crs`. `rdf:Seq/Bag` → `Seq`, `rdf:Alt` → `Alt` có `xml:lang`, phần tử có `rdf:parseType="Resource"` hoặc con lồng → `Struct` (chỉ đọc tên cho `Look`).
- Số: regex `^[+-]?\d+(\.\d+)?$`; "True/False" cho bool; giá trị khác ⇒ `invalid`.

### 2.4 Ánh xạ
- Duyệt `XmpDoc.crs`; tra bảng theo `crs` chính xác rồi `crs_prefix`; không thấy ⇒ `unknown`. Áp `Transform`, kẹp theo schema P02 (dùng catalog L01/P02), ghi path vào overlay.
- Ưu tiên: `ColorGrade*` thắng `SplitToning*` (hai pha: gom rồi giải xung đột). `WhiteBalance` quyết định có ghi `wb.temp_k/tint` hay không.
- `points255`: parse "x, y" → (x/255, y/255), sắp ổn định theo x, gộp x trùng (lấy y trung bình), thêm (0,0)/(1,1) nếu thiếu, identity ⇒ bỏ; gọi validator curve P06.
- Họ PV cũ: nếu có `Exposure`/`FillLight`/… và không có `*2012` ⇒ `accuracy = low`.
- `requires_target`: nếu path chưa tồn tại trong schema (vd. `effects.vignette.style` khi L03 chưa CHG) ⇒ ghi `approximated` với note "chưa có thông số tương ứng" thay vì lỗi.

### 2.5 Golden có điều kiện
- `testdata/golden/xmp/` chỉ chứa manifest (hash) + bản render LiteRAW; bản tham chiếu nằm ở kho nội bộ QA được Legal duyệt, tải bằng script khi chạy CI có biến `LITERAW_XMP_REF_DIR`; vắng ⇒ test `skipped(license)`.
- Báo cáo ΔE00 theo nhóm (tone, HSL, grading, curve) để hiệu chỉnh hệ số approx; đổi hệ số qua PR có bằng chứng R2.

### 2.6 Xuất (v1, cờ)
- Ghi `x:xmpmeta/rdf:RDF/rdf:Description` thuộc tính `crs:*` theo mục `invertible`, `crs:Version`/`ProcessVersion` từ hằng trong bảng, `crs:Name` `rdf:Alt`, `crs:PresetType="Normal"`, `crs:HasSettings="True"`; không thêm trường thương hiệu khác.

### 2.7 Phương án đã loại
| Phương án | Lý do loại |
|---|---|
| Hardcode match trong Rust | Khó cập nhật khi LR thêm trường; RISK-011 (cập nhật bằng dữ liệu) |
| Dùng XMP Toolkit SDK | License/clean-room; nặng |
| Giải mã `RGBTable` để tái tạo look | Định dạng không công bố — vi phạm Điều 9 |
| Map họ PV cũ bằng công thức | Không có nguồn công khai; tỉ lệ người dùng thấp |

## 3. Contracts
- `contracts/xmp-map.md`, `contracts/xmp_map.sample.toml`, `contracts/xmp_types.rs`, `contracts/clean-room-sources.md`; IPC bổ sung `SPEC-L01/contracts/ipc-preset.md` (qua CHG khi L01 Approved).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit parse | 4 dạng tương đương, bộ độc 25 tệp, fuzz | TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001 |
| Unit map | từng họ trường, unsupported/unknown/kẹp, PV cũ | TC-UNIT-PRESET-007…012, TC-UNIT-XMP-002…006 |
| Unit clean-room | bảng có nguồn, không binary cấm | TC-UNIT-XMP-007 |
| Integration | XMP-SET coverage, lô + trùng id | TC-INT-XMP-001, TC-INT-XMP-002 |
| Golden | ΔE00 vs tham chiếu (có điều kiện) | TC-GOLD-XMP-001 |
| E2E | nhập thư mục, báo cáo vi/en; xuất (v1) | TC-E2E-XMP-001, TC-E2E-XMP-002 |
| Perf | 1 tệp, lô 100 | TC-PERF-XMP-001 |
| Round-trip | xuất → nhập | TC-UNIT-PRESET-015 |

## 5. Rollout
- MVP: nhập (REQ-L02-01…21, 23, 24) không cờ. v1: xuất sau cờ `xmp-export` (FR-121).
- Cập nhật bảng ánh xạ = cập nhật dữ liệu + test, không đổi code (trừ transform mới).
- CHG đề xuất: 06_DATA_MODEL §4 (PV, Sharpness, look.bw), TC-UNIT-PRESET-012, L01 `ipc-preset.md`.

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| Kết quả khác LR rõ rệt (RISK-006) | Badge + báo cáo approx; hiệu chỉnh R2; golden theo nhóm |
| Không được phép dùng bản xuất LR (BLK-005) | Golden có điều kiện; đánh giá thị giác nội bộ thay thế |
| LR đổi tên/thêm trường | `unknown` giữ nguyên văn; cập nhật bảng dữ liệu |
| XML độc | Giới hạn + DTD tắt + fuzz |
