---
id: PLAN-L02
spec: SPEC-L02
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-L02 (Nhập preset `.xmp`)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Không mạng; preset chỉ lưu tên tệp gốc trong `extra.xmp_file_name`, không đường dẫn; báo cáo sao chép không đường dẫn |
| 2 Không phá hủy | ✔ | Nhập tạo preset mới trong thư mục user; không đụng ảnh; trùng id ⇒ trả trạng thái trùng để hỏi Thay thế / Giữ cả hai |
| 3 Hiệu năng | ✔ | ≤ 20 ms/tệp; lô chạy job nền |
| 4 Chính xác màu | ✔ | Golden NFR-036 (≤ 3 ΔE00) có điều kiện BLK-005; phân loại approx trung thực |
| 5 i18n | ✔ | `common.xmp_import.*` + `preset.import.{xmp,badge_xmp}` khớp `locale.schema.json`; tên `crs` là dữ liệu |
| 6 Tooltip | ✔ | Nút Nhập (`preset.import.xmp`), badge (`preset.import.badge_xmp`), tab báo cáo |
| 7 Rào chắn | ✔ | WB/optics opt-in (L01); không thêm look ẩn; báo rõ xấp xỉ/bỏ qua |
| 8 License | ✔ | Không asset bên thứ ba; testdata tự tạo; `quick-xml`/`toml` qua `cargo deny check` |
| 9 Clean-room | ✔ | `contracts/clean-room-sources.md`; không SDK/bảng nhị phân |
| 10 Test-first | ✔ | XMP-SET + bộ độc + fuzz trước code |
| 11 A11y | ✔ | Dialog tab bàn phím, bảng có header, nhãn chữ không chỉ màu |
| 12 Ổn định | ✔ | Giới hạn byte/sâu/nút; DTD tắt; lỗi 1 tệp không dừng lô |

## 2. Thiết kế
### 2.1 Vị trí
- `crates/literaw-preset/src/xmp/` — `mod.rs`, `parse.rs` (`quick-xml` reader streaming, đếm sâu/nút, từ chối `DocType`/`Decl` encoding lạ; chuẩn hóa thuộc tính/phần tử thành `XmpDoc`), `map.rs` (nạp `xmp_map.toml` một lần bằng `include_str!` + validate lúc test CI), `transform.rs`, `report.rs` (`export.rs` hoãn sau v1). Đặt trong `literaw-preset` để dùng chung `PresetFile`, `PresetLibrary`, `rule_of`, `WbOverlay` và giữ đúng đồ thị crate (`literaw-preset → {literaw-core, literaw-io}`, `tools/check-crate-graph.sh`).
- `resources/xmp/xmp_map.toml` — bảng ánh xạ thật; `testdata/xmp/` — XMP-SET tự tạo + bộ độc (có `README.md` nguồn).
- `crates/literaw-app/src/preset/xmp_commands.rs` — `preset_import_xmp`, `preset_import_xmp_batch` (Job F04, sau CHG cộng thêm `JobKind::PresetImportXmp`), `preset_import_xmp_batch_result` (lưu tạm kết quả theo `JobId` trong bộ nhớ, LRU giới hạn để `job://done.summary` ≤ 16 KB).
- `ui/src/lib/preset/ImportReportDialog.svelte` (tải bằng `import()` động từ `PresetBrowser.svelte` để giữ ngân sách initial shell JS).

### 2.2 Luồng
```mermaid
sequenceDiagram
  participant UI
  participant App as literaw-app
  participant X as literaw-preset::xmp
  participant L as literaw-preset::library
  UI->>App: preset_import_xmp(path, onDuplicate)
  App->>X: read ≤ 1 MiB → parse(XmpDoc)
  X->>X: map(XmpDoc, XmpMap) → PresetFile? + ImportReport
  alt 0 path mapped
    App-->>UI: {status: no_mapped_settings, report}
  else có path mapped
    App->>L: check id x_<16hex> + validate (load_preset) + save
    alt trùng id & onDuplicate = ask
      App-->>UI: {status: duplicate, existingPresetId, report}
    else ghi thành công
      App-->>UI: {status: imported, presetId, report, loadReport}
    end
  end
```

### 2.3 Parser
- `quick_xml::Reader` với `trim_text`, không mở rộng entity tự định nghĩa (chỉ 5 entity XML chuẩn + tham chiếu số); gặp `Event::DocType` ⇒ lỗi `xmp_doctype`. Mã hóa: UTF-8 (BOM tùy chọn) hoặc UTF-16 LE/BE có BOM → chuyển UTF-8 trước khi parse; khác ⇒ `xmp_encoding`.
- Theo dõi bảng namespace theo scope (`xmlns:*`), so URI `CRS_NS`; thuộc tính trên `rdf:Description` và phần tử con cùng được đưa vào `XmpDoc.crs` (trùng tên ⇒ giữ giá trị sau và ghi `info`). `rdf:Seq`/`rdf:Bag` → `Seq`, `rdf:Alt` → `Alt` có `xml:lang`, phần tử có `rdf:parseType="Resource"` hoặc con lồng → `Struct` (chỉ đọc tên cho `Look`).
- Phát hiện sớm định dạng không hỗ trợ theo đuôi/nội dung: `.lrtemplate` ⇒ `xmp_lrtemplate`, `.dcp`/`.dcpx` ⇒ `xmp_dcp`, XML hợp lệ nhưng không có thuộc tính/phần tử thuộc `CRS_NS` ⇒ `xmp_no_settings`.
- Số: regex `^[+-]?\d+(\.\d+)?$`; `"True"`/`"False"` (hoặc `"1"`/`"0"` với `Bool`) cho bool; giá trị khác ⇒ `invalid`.

### 2.4 Ánh xạ
- Duyệt `XmpDoc.crs`; tra bảng theo `crs` chính xác rồi `crs_prefix`; không thấy ⇒ `unknown` (rút gọn ≤ 64 ký tự và lưu vào `extra.xmp_unknown`).
- Đường dẫn `target` trong `xmp_map.toml` dùng dạng chấm (`exposure.ev`) và đổi sang JSON Pointer (`/exposure/ev`) khi kiểm tra với `params_schema()` (P02) và `rule_of()` (L01). Ngoại lệ duy nhất đã chốt là WB tương đối của L01 (`wb.relative.{temp_mired_delta,tint_delta}`).
- Áp `Transform` (gồm `PiecewiseLinear` đối xứng lẻ cho `tint_table`), kẹp theo khoảng schema P02 / `WbRelative`, **lượng tử hóa giá trị lá số nguyên về JSON integer** (tròn half-away-from-zero, không xuất `12.0` cho lá `i16`/`u16`/`u8` vì `load_preset` kiểm chặt kiểu nguyên), ghi vào overlay.
- Logic kết hợp (hai pha: gom rồi giải xung đột):
  1. **Grading:** `ColorGrade*` thắng `SplitToning*` cho cùng kênh (DEC-094), ghi mục `info` khi ghi đè.
  2. **WB:** `WhiteBalance = As Shot` ⇒ bỏ qua overlay WB (không tính thiếu trong coverage); `Auto` ⇒ `wb.mode = "auto"`; `Custom` hoặc tên WB có kèm `Temperature`/`Tint` ⇒ `WbOverlay::Absolute`; tên WB không kèm `Temperature`/`Tint` ⇒ `unsupported`; khi không có WB tuyệt đối mà có `IncrementalTemperature`/`IncrementalTint` ⇒ `WbOverlay::Relative` với đủ cả 2 trường (trường thiếu điền `0`, vì `WbRelative` có `deny_unknown_fields`).
  3. **Curve (`points255`):** theo SPEC-P06 §7 — parse `"x, y"` → `(round(x/255, 1e-4), round(y/255, 1e-4))`, sắp ổn định theo `x`, trùng `x` sau làm tròn giữ điểm sau, `> 16` điểm lấy mẫu lại 16 điểm đều theo REQ-P06-11, đảm bảo ≥ 2 điểm trong `[0, 1]`, đường identity `(0,0)(1,1)` ⇒ bỏ.
  4. **Parametric splits:** nếu tệp có 1..3 trường `Parametric{Shadow,Midtone,Highlight}Split`, điền phần thiếu từ mặc định P02 `[0.25, 0.5, 0.75]`, kẹp theo `prefixItems` (`[0.05..0.45]`, `[0.30..0.70]`, `[0.55..0.95]`) và đảm bảo tăng nghiêm ngặt; ghi mảng 3 phần tử `curve.parametric.splits`.
  5. **Vignette:** `PostCropVignetteHighlightContrast → effects.vignette.highlights`; `PostCropVignetteStyle` có `target = None`, ghi vào `approximated` với `note_key = common.xmp_import.note.vignette_style_fixed`.
  6. **Họ PV cũ:** nếu có trường họ cũ (`Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity`, `ToneCurve`, `ToneCurveName`) và không có trường `*2012` tương ứng ⇒ không map họ cũ, ghi `unsupported` (`legacy_process`), đặt `accuracy = low`.
  7. **Metadata & lưu thư viện:** `name = PresetName::Text` (ưu tiên `vi` → `x-default` → mục đầu → tên tệp không đuôi, ≤ 80 ký tự); `description` từ `crs:Description` cắt ≤ 80 ký tự (bỏ nếu rỗng); `folder` từ `crs:Group` chuẩn hóa tương thích `PresetLibrary::validate_folder` (bỏ ký tự không hợp lệ, ≤ 128 byte, rỗng ⇒ root); `provenance = Provenance { source: ImportXmp, ..default }`; `extra` lưu `xmp_file_name`, `xmp_copyright?`, `xmp_uuid?`, `xmp_unknown?`, `xmp_accuracy`, `xmp_unsupported_count`; `id = "x_" + 16 hex blake3(canonical)` (khi `DuplicatePolicy::KeepBoth` dùng hậu tố số `_2`, `_3`… hợp lệ `^[a-z0-9_]{1,64}$`).

### 2.5 Golden có điều kiện
- `testdata/golden/xmp/` chỉ chứa manifest (hash) + bản render LiteRAW; bản tham chiếu nằm ở kho nội bộ QA được Legal duyệt (BLK-005), tải bằng script khi chạy CI có biến `LITERAW_XMP_REF_DIR`; vắng ⇒ test `skipped(license)`.
- Báo cáo ΔE00 theo nhóm (tone, HSL, grading, curve) để hiệu chỉnh hệ số approx; đổi hệ số qua PR có bằng chứng REA-02.

### 2.6 Xuất `.xmp` (hoãn sau v1)
- Giữ thiết kế tham khảo cho hậu v1 (FR-121, cờ `xmp-export`): ghi `x:xmpmeta/rdf:RDF/rdf:Description` thuộc tính `crs:*` theo mục `invertible = true`, `crs:Version`/`ProcessVersion` từ bảng, `crs:Name` `rdf:Alt`, `crs:PresetType="Normal"`, `crs:HasSettings="True"`; không thêm trường thương hiệu khác. Chưa thêm lệnh IPC ở v1.

### 2.7 Phương án đã loại
| Phương án | Lý do loại |
|---|---|
| Đặt importer trong `crates/literaw-io` | Vi phạm đồ thị crate (`literaw-io` không phụ thuộc `literaw-core`); `literaw-preset` là chủ sở hữu preset (CHG-0051) |
| Đổi kiểu trả về `preset_import_file` của L01 | Phá vỡ hợp đồng SPEC-L01 đã Approved; tách lệnh cộng thêm `preset_import_xmp` chỉ tăng minor `apiVersion` |
| Nhồi danh sách `ImportReport` vào `job://done.summary` | Có thể vượt trần 16 KB (REQ-F04-08) khi nhập thư mục lớn |
| Hardcode match trong Rust | Khó cập nhật khi LR thêm trường; bảng dữ liệu `xmp_map.toml` dễ kiểm chứng nguồn clean-room |
| Dùng XMP Toolkit SDK / giải mã `RGBTable` | Vi phạm Hiến chương Điều 8–9 |
| Map họ PV cũ bằng công thức | Không có nguồn công khai; độ chính xác thấp |

## 3. Contracts
- `contracts/xmp-map.md`, `contracts/xmp_map.sample.toml`, `contracts/xmp_types.rs`, `contracts/clean-room-sources.md`.
- IPC cộng thêm trên `literaw-app`: `preset_import_xmp`, `preset_import_xmp_batch`, `preset_import_xmp_batch_result` (đăng ký `tauri-specta`, không sửa lệnh L01). Cần CHG cộng thêm `JobKind::PresetImportXmp` (`"preset.import_xmp"`) vào `SPEC-F04` (`REQ-F04-21`) trước T-L02-05.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit parse | 4 dạng tương đương, bộ độc 25 tệp, fuzz | TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001 |
| Unit map | từng họ trường, unsupported/unknown/kẹp, PV cũ, kiểu integer & `WbRelative` | TC-UNIT-PRESET-007…012, TC-UNIT-XMP-002…006 |
| Unit clean-room | bảng có nguồn, không binary cấm | TC-UNIT-XMP-007 |
| Integration | XMP-SET coverage, lô + hủy + trùng id + payload `job://done` ≤ 16 KB | TC-INT-XMP-001, TC-INT-XMP-002 |
| Golden | ΔE00 vs tham chiếu (có điều kiện BLK-005) | TC-GOLD-XMP-001 |
| E2E | nhập thư mục, báo cáo vi/en, badge XMP | TC-E2E-XMP-001 |
| Perf | 1 tệp (criterion), lô 100 (E2E) | TC-PERF-XMP-001 |
| Round-trip (hoãn sau v1) | xuất → nhập | TC-UNIT-PRESET-015, TC-E2E-XMP-002 |

## 5. Rollout
- V1: nhập `.xmp` (REQ-L02-01…21, 23, 24) không cờ; xuất `.xmp` (FR-121, REQ-L02-22) hoãn sau v1.
- Cập nhật bảng ánh xạ = cập nhật `resources/xmp/xmp_map.toml` + `contracts/clean-room-sources.md` + test, không đổi code (trừ transform mới).
- CHG liên quan: (1) CHG cộng thêm `JobKind::PresetImportXmp` cho SPEC-F04 trước T-L02-05; (2) CHG/đợt sync tài liệu cập nhật `06_DATA_MODEL_FORMATS.md` §4 (PV, Sharpness, `look.bw`), `02_UNIT_TEST_PLAN.md` (`TC-UNIT-PRESET-012`), `04_IMPLEMENTATION_PLAN.md` (`IMP-IO-009`).

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| Kết quả khác LR rõ rệt (RISK-006) | Badge + báo cáo approx; hiệu chỉnh REA-02 (`tint_table`, `IncrementalTemperature`, `GrainFrequency`); golden theo nhóm khi được phép |
| Không được phép dùng bản xuất LR (BLK-005) | Golden có điều kiện; đánh giá thị giác nội bộ thay thế, không chặn phát hành v1 |
| CHG `JobKind::PresetImportXmp` chưa duyệt | Mở CHG nhỏ trước T-L02-05; không dùng `JobKind` sai ngữ nghĩa |
| LR đổi tên/thêm trường | `unknown` giữ nguyên văn trong `extra.xmp_unknown`; cập nhật bảng dữ liệu |
| XML độc | Giới hạn byte/sâu/nút + DTD tắt + fuzz `xmp_parse` |
