---
id: SPEC-L02
title: "Nhập preset Lightroom/ACR `.xmp` — parser RDF/XML an toàn, bảng ánh xạ `crs:*` → tham số LiteRAW dữ liệu hóa (`xmp_map.toml`: exact/approx/unsupported + phép biến đổi), báo cáo nhập (đã map, xấp xỉ, không hỗ trợ, lạ, bị kẹp), golden so với bản render tham chiếu khi được phép, clean-room chỉ từ đặc tả XMP công khai"
status: Approved         # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: Tech Lead (A/R) · Imaging Lead (C — ý nghĩa xấp xỉ từng slider) · Legal (C — clean-room, bộ tham chiếu) · QA (C — bộ XMP-SET, golden) · UX (C — báo cáo nhập)
refs:
  fr: [FR-120, FR-121, FR-122]
  us: [US-038, US-046]
  nfr: [NFR-004, NFR-029, NFR-032, NFR-036, NFR-046, NFR-056, NFR-057]
  br: [BR-003, BR-005]
  imp: [IMP-IO-009, IMP-IO-010, IMP-SEC-003, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-012, DEC-013, DEC-019, DEC-094, DEC-154]
  risk: [RISK-006]
  blk: [BLK-005]
  depends: [SPEC-L01, SPEC-P02, SPEC-P05, SPEC-P06, SPEC-P07, SPEC-P09, SPEC-P10, SPEC-L03, SPEC-F04, SPEC-F05]
  consumers: [SPEC-L04, SPEC-U03]
---
# SPEC-L02 — Nhập preset Lightroom/ACR `.xmp`

> Thuật ngữ: Concept Clarity §2 (Preset = tập tham số). Hiến chương 9 (clean-room — **không** dùng mã/SDK/bảng nhị phân độc quyền của Adobe; chỉ đặc tả công khai và tệp do nhóm tự tạo), 12 (parser an toàn), 7.2 (mô tả trung thực: nói rõ "xấp xỉ"). Preset đích là `PresetFile` của **SPEC-L01** (overlay, nhóm, `provenance.source = import_xmp`, crate `crates/literaw-preset`). Thang/đơn vị tham số đích: SPEC-P02 `params.schema.json`. WB: SPEC-P05 (REQ-P05-02, Duv = −tint/3000, Q-P05-05). Curve: SPEC-P06 §7 (điểm 0–255 → 0–1, làm tròn 1e-4, trùng x lấy điểm sau, > 16 điểm lấy mẫu lại). HSL/grading: SPEC-P07. Sharpen/NR: SPEC-P09. Lens: SPEC-P10. Grain/vignette: SPEC-L03 (v1 đã có `effects.vignette.highlights` qua CHG-0097; không có `effects.vignette.style` — tối góc cố định kiểu exposure). Quyết định: **DEC-094**, **CHG-0107**. Nguồn thiết kế: `04-architecture/06_DATA_MODEL_FORMATS.md` §4 (bảng phác — spec này thay thế phần lệch, §9), `08-qa/02_UNIT_TEST_PLAN.md` TC-UNIT-PRESET-007…015, playbook REA (REA-01 tự tạo tệp, REA-02 dò slider hộp đen).

## 1. Bối cảnh & mục tiêu
Người dùng VN/CN đã sở hữu hàng trăm preset Lightroom (mua, tải, tự làm). Nhập được `.xmp` là điều kiện chuyển sang LiteRAW (US-038, RISK-006 "khác biệt so với LR"). Mục tiêu: (1) đọc an toàn mọi `.xmp` preset của LR Classic/ACR (dạng thuộc tính hoặc phần tử, namespace tiền tố khác nhau); (2) ánh xạ **≥ 90 % tham số phổ biến** (FR-120) sang tham số LiteRAW bằng **bảng dữ liệu** có phân loại `exact` / `approx` / `unsupported` và phép biến đổi minh bạch; (3) **báo cáo trung thực** cho người dùng cái gì đã map, cái gì chỉ xấp xỉ, cái gì bỏ qua; (4) đo độ giống bằng golden so với bản xuất Lightroom **chỉ khi bộ tham chiếu được phép** (NFR-036, BLK-005).

Người hưởng lợi: photographer chuyển từ Lightroom, Trend Curator (chuyển preset nguồn sang pack L04), SPEC-L01 (nhận `PresetFile`).

## 2. Phạm vi
- **Trong phạm vi v1:**
  - Parser XMP (RDF/XML, ISO 16684-1) trong `crates/literaw-preset/src/xmp/`: thuộc tính ≡ phần tử, `rdf:Seq`/`rdf:Alt`/`rdf:Bag`/`rdf:li`, `x:xmpmeta` có hoặc không, nhận diện namespace `crs` theo URI `http://ns.adobe.com/camera-raw-settings/1.0/` (không theo tiền tố); giới hạn an toàn, không DTD/entity.
  - `resources/xmp/xmp_map.toml` (dữ liệu, có version) + `contracts/xmp-map.md` (bảng cho người): cơ bản (exposure, tone), presence, WB (tuyệt đối + tăng dần qua `WbOverlay::Relative`), curve PV2012 + RGB + parametric, HSL 8 dải, split toning / color grading, sharpen, NR, vignette sau crop (gồm `effects.vignette.highlights`; `PostCropVignetteStyle` đi nhánh xấp xỉ không ghi path riêng), grain, lens profile (nhóm `optics` opt-in), grayscale (xấp xỉ `saturation = −100`).
  - Danh sách `unsupported` có chủ đích (profile/look/bảng màu nhị phân, calibration, trộn kênh B&W `GrayMixer*`, mask cục bộ, spot heal, upright, crop…) và `unknown` (không có trong bảng).
  - `ImportReport` + UI `ImportReportDialog`; nhập một tệp (`preset_import_xmp`), nhiều tệp hoặc thư mục (`preset_import_xmp_batch` + `preset_import_xmp_batch_result`, job nền có tiến độ); tên/thư mục từ `crs:Name`/`crs:Group`.
  - Bộ kiểm thử XMP-SET (≥ 30 tệp tự tạo), fuzz `xmp_parse`, golden `TC-GOLD-XMP-001` có điều kiện license (BLK-005).
- **Ngoài phạm vi (Out of scope):**
  - Giải mã/tái tạo profile, Look, `crs:RGBTable`, `crs:Table_*`, `crs:LookTable` (dữ liệu nhị phân/định dạng không công bố — DEC-094) — chỉ báo "không hỗ trợ" + tên.
  - Nhập sidecar `.xmp` của ảnh (cài đặt từng ảnh, crop, spot heal) — chỉ preset.
  - `.lrtemplate` (Lua cũ), `.dcp`, `.dcpx`, profile `.xmp` (`crs:PresetType = Look` có `crs:Table_*` chỉ nhập slider kèm, xem REQ-L02-10/11), catalog `.lrcat`.
  - Mô phỏng thuật toán Lightroom (pixel-exact) — chỉ xấp xỉ theo hành vi công khai; NFR-036 là ngưỡng thống kê.
  - **Hoãn sau v1 (CHG-0107):** xuất `.xmp` (`FR-121`, `REQ-L02-22`, `AC-L02-11`, `T-L02-09`, cờ `xmp-export`); nhập mask cục bộ (`MaskGroupBasedCorrections`, gradient/radial/brush — Q5); trộn kênh B&W `GrayMixer*` (Q8); kiểu tối góc `Paint Overlay` (Q9, khớp SPEC-L03).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L02-01 | Ubiquitous | Parser SHALL đọc XMP RDF/XML với thuộc tính và phần tử con tương đương (`crs:Exposure2012="+0.50"` ≡ `<crs:Exposure2012>0.50</crs:Exposure2012>`), `rdf:Seq/Alt/Bag/li`, `rdf:Description` nhiều khối, có/không `x:xmpmeta`/`<?xpacket?>`; nhận namespace theo URI, không theo tiền tố; số theo dạng XMP Real/Integer (dấu `+` tùy chọn, dấu chấm thập phân, không locale). | FR-120, TC-UNIT-PRESET-013 |
| REQ-L02-02 | Unwanted | IF tệp > 1 MiB, độ sâu > 64, > 10 000 nút, có `<!DOCTYPE`/`<!ENTITY`, mã hóa không phải UTF-8/UTF-16 có BOM, hoặc XML không hợp lệ THEN parser SHALL từ chối với `E_PRESET_INVALID{reason:"xmp_*", pointer}` không panic, không đọc tệp/URL ngoài, không mở rộng entity; target fuzz `xmp_parse` SHALL chạy 1 h nightly sạch. | Hiến chương 12, IMP-SEC-003, NFR-032, TC-UNIT-PRESET-014 |
| REQ-L02-03 | Ubiquitous | Ánh xạ SHALL được dữ liệu hóa trong `resources/xmp/xmp_map.toml` (version, mỗi mục: `crs`/`crs_prefix`, `target?`, `kind ∈ {exact, approx, unsupported, metadata}`, `transform?`, `note_key?`, `source`); không có tên trường `crs:*` cứng trong code ngoài bảng (trừ logic kết hợp tài liệu hóa ở `plan.md` §2.4); CI SHALL kiểm mọi `target` không bắt đầu bằng `@` tồn tại trong `params.schema.json` (SPEC-P02) với lớp preset ≠ `never` (SPEC-L01 `rule_of`) hoặc thuộc tập WB tương đối L01 (`wb.relative.{temp_mired_delta,tint_delta}`), và `transform` thuộc tập cho phép. | IMP-IO-009, DEC-012, DEC-094 |
| REQ-L02-04 | Ubiquitous | Preset nhập SHALL là preset **một phần**: chỉ trường có mặt trong tệp mới sinh overlay (L01 REQ-L01-02); trường vắng không sinh giá trị mặc định; `groups` của preset suy ra từ nhóm các path được map theo `literaw_preset::rule_of` (L01 `contracts/amount-rules.md`); mọi lá số nguyên trong `DevelopParams` SHALL được lượng tử hóa thành JSON integer khớp validator L01. Nếu tệp có `crs:*` nhưng 0 path được map hợp lệ, bộ chuyển đổi vẫn trả đầy đủ `ImportReport` và không ghi tệp preset rỗng vào thư viện. | FR-123, BR-006 |
| REQ-L02-05 | Ubiquitous | Các trường cơ bản SHALL map theo bảng `contracts/xmp-map.md` §2: `Exposure2012 → exposure.ev` (exact, kẹp ±5), `Contrast2012/Highlights2012/Shadows2012/Whites2012/Blacks2012 → tone.*` (approx, 1:1), `Texture/Clarity2012/Dehaze → presence.*` (approx, 1:1), `Vibrance/Saturation → vibrance/saturation` (approx, 1:1). | FR-120, TC-UNIT-PRESET-007, TC-UNIT-PRESET-008 |
| REQ-L02-06 | Ubiquitous | WB SHALL map: `WhiteBalance = As Shot` → không overlay WB (ghi nhận đã xử lý, không làm giảm coverage); `Auto` → `wb.mode = auto`; `Custom` (hoặc tên preset WB kèm `Temperature`) với `Temperature`/`Tint` → `wb.mode = custom`, `wb.temp_k` (exact, kẹp 2000–50000), `wb.tint` (approx, qua `tint_table` dữ liệu hóa `piecewise_linear` — khởi tạo đồng nhất, kẹp ±150, hiệu chỉnh bằng REA-02 theo Q4/Q-P05-05); tên preset WB không kèm `Temperature`/`Tint` → `unsupported`; `IncrementalTemperature`/`IncrementalTint` (khi không có WB tuyệt đối) → `WbOverlay::Relative` của L01 (`wb.relative.temp_mired_delta = −3·v` kẹp ±200, `wb.relative.tint_delta = v` kẹp ±150, approx `[ƯỚC LƯỢNG]`, trường thiếu điền `0` để hợp lệ schema L01); mọi WB thuộc nhóm `wb` opt-in (L01 REQ-L01-09). | FR-120, REQ-P05-02, REQ-L01-13 |
| REQ-L02-07 | Ubiquitous | Curve SHALL map `ToneCurvePV2012`, `ToneCurvePV2012Red/Green/Blue` (Seq `"x, y"` 0–255) → `curve.rgb/r/g/b` theo quy ước chuẩn hóa SPEC-P06 §7 (÷255, làm tròn `1e-4`, sắp theo `x`, trùng `x` sau làm tròn giữ điểm sau, `> 16` điểm lấy mẫu lại 16 điểm đều theo REQ-P06-11, đảm bảo ≥ 2 điểm trong `[0, 1]`); đường identity `(0,0)(255,255)` → không overlay; `ToneCurveName2012` khác `Linear` mà không có điểm → báo `unsupported` (`named_curve`); `ParametricShadows/Darks/Lights/Highlights → curve.parametric.*` (approx 1:1), `ParametricShadowSplit/MidtoneSplit/HighlightSplit → curve.parametric.splits` (÷100, điền vị trí thiếu từ mặc định P02 `[0.25, 0.5, 0.75]`, kẹp theo `prefixItems` và kiểm tăng nghiêm ngặt). | FR-120, TC-UNIT-PRESET-009, SPEC-P06 §7 |
| REQ-L02-08 | Ubiquitous | HSL SHALL map `HueAdjustment*/SaturationAdjustment*/LuminanceAdjustment*` cho 8 dải Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta → `hsl.<band>.h/s/l` (approx, 1:1; tâm dải khác nhau ghi trong `note_key`). | FR-120, TC-UNIT-PRESET-010 |
| REQ-L02-09 | Ubiquitous | Grading SHALL map `ColorGrade{Shadow,Midtone,Highlight,Global}{Hue,Sat,Lum}`, `ColorGradeBlending` → `grading.{shadows,mids,highlights,global}.{h,s,l}`, `grading.blending`; `SplitToning{Shadow,Highlight}{Hue,Saturation}`, `SplitToningBalance` → `grading.{shadows,highlights}.{h,s}`, `grading.balance`; khi tệp có cả hai họ cho cùng kênh, giá trị `ColorGrade*` SHALL thắng (DEC-094) và trùng lặp được ghi `info` trong báo cáo. | FR-120, DEC-094, TC-UNIT-PRESET-011 |
| REQ-L02-10 | Ubiquitous | Các trường sau SHALL map approx: `Sharpness/SharpenRadius/SharpenDetail/SharpenEdgeMasking → sharpen.amount/radius/detail/mask` (1:1, cùng thang 0–150 — CHG-0107 Q2), `LuminanceSmoothing/LuminanceNoiseReductionDetail/ColorNoiseReduction → denoise.luma/luma_detail/chroma`, `PostCropVignette{Amount,Midpoint,Feather,Roundness} → effects.vignette.{amount,midpoint,feather,roundness}`, `PostCropVignetteHighlightContrast → effects.vignette.highlights` (CHG-0097), `PostCropVignetteStyle` → ghi `approximated` không tạo path đích (v1 dùng tối góc kiểu exposure cố định theo SPEC-L03; ghi chú `common.xmp_import.note.vignette_style_fixed`), `GrainAmount/GrainSize/GrainFrequency → effects.grain.amount/size/roughness` (`GrainFrequency → 100 − v`, `[ƯỚC LƯỢNG]`, không bao giờ ghi `effects.grain.seed`), `LensProfileEnable/LensProfileDistortionScale/LensProfileVignettingScale → lens.enable/distortion/vignette` (nhóm `optics` opt-in); `ConvertToGrayscale = True` → `saturation = −100` (approx; ghi chú `grayscale_desat`). | FR-120, CHG-0097, CHG-0107 |
| REQ-L02-11 | Unwanted | IF tệp chứa trường thuộc danh sách `unsupported` (`CameraProfile`, `CameraProfileDigest`, `Look`, `RGBTable`, `RGBTableAmount`, `Table_*`, `LookTable`, `ProfileName`; calibration `ShadowTint`, `{Red,Green,Blue}{Hue,Saturation}`; `GrayMixer*`; mask `MaskGroupBasedCorrections`, `GradientBasedCorrections`, `CircularGradientBasedCorrections`, `PaintBasedCorrections`; `RetouchInfo`, `RetouchAreas`, `RedEyeInfo`; `LensManual*`, `LensProfileName/Filename/Digest/Setup`, `VignetteAmount/Midpoint`, `Defringe*`, `AutoLateralCA`, `Upright*`, `Perspective*`; NR phụ `LuminanceNoiseReductionContrast`, `ColorNoiseReductionDetail`, `ColorNoiseReductionSmoothness`; `Crop*`, `HasCrop`) THEN importer SHALL bỏ qua trường, không lỗi, ghi vào `unsupported` kèm tên (và `crs:Look/Name` nếu có) để UI liệt kê. | FR-120, DEC-094, TC-UNIT-PRESET-012, Hiến chương 7.2 |
| REQ-L02-12 | Unwanted | IF có trường `crs:*` không có trong bảng (kể cả trường của phiên bản LR mới) THEN importer SHALL ghi vào `unknown` (tên + giá trị rút gọn ≤ 64 ký tự) và giữ nguyên văn trong `extra.xmp_unknown` của preset; không lỗi. | Hiến chương 12.2 |
| REQ-L02-13 | Unwanted | IF giá trị ngoài khoảng schema đích hoặc không phân tích được THEN importer SHALL kẹp (ngoài khoảng) hoặc bỏ (không phân tích được) và ghi vào `clamped`/`invalid` với giá trị gốc; không có NaN/Inf nào vào preset. | Hiến chương 4.3 |
| REQ-L02-14 | State | WHILE tệp chỉ chứa trường họ PV cũ (`Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity`, `ToneCurve`, `ToneCurveName` không có hậu tố `2012` và không có trường PV2012+ tương ứng), importer SHALL không map các trường họ cũ, ghi `unsupported` với `note_key = common.xmp_import.note.legacy_process` và gắn `accuracy = low` cho báo cáo (không lọc bằng ngưỡng số `crs:ProcessVersion < 11.0`, xem §9 Q1). | FR-120, §9 Q1 |
| REQ-L02-15 | Ubiquitous | Mỗi lần nhập SHALL trả `ImportReport {mapped[], approximated[], unsupported[], unknown[], clamped[], invalid[], info[], process_version, coverage, accuracy}`; `coverage = |mapped ∪ approximated ∩ COMMON_SET| / |có mặt ∩ COMMON_SET|` (không tính `WhiteBalance = As Shot` là thiếu) với `COMMON_SET` cố định trong `xmp_map.toml` (68 trường phổ biến, `contracts/xmp-map.md` §7); UI SHALL hiển thị tóm tắt và danh sách mở rộng 4 tab, mỗi mục có tên dễ hiểu (key i18n) và tên `crs` gốc. | FR-120 AC "báo cáo thông số bỏ qua" |
| REQ-L02-16 | Ubiquitous | Trên bộ XMP-SET (≥ 30 preset do nhóm tự tạo, phủ mọi nhóm slider phổ biến, có cả preset trắng đen, film, split toning), `coverage` trung bình SHALL ≥ 90 % và không tệp nào < 75 %. | FR-120, IMP-IO-009 |
| REQ-L02-17 | Optional | WHERE có bộ tham chiếu được Legal chấp thuận bằng văn bản (BLK-005 — ảnh RAW license cho phép + bản xuất Lightroom do nhóm tự render bằng bản quyền hợp lệ), golden SHALL đo ΔE00 trung bình ≤ 3 (DEC-094, NFR-036) giữa LiteRAW (preset nhập, Amount 100) và bản xuất tham chiếu **chỉ trên preset có `unsupported = ∅`**; kết quả theo từng nhóm slider được báo cáo để hiệu chỉnh `transform`. | NFR-036, DEC-094, BLK-005, §9 Q6/Q7 |
| REQ-L02-18 | Ubiquitous | Hiện thực SHALL clean-room: nguồn được phép là đặc tả XMP công khai (ISO 16684-1 / XMP Specification Part 1–3), đặc tả DNG công khai, trang trợ giúp công khai mô tả slider, tệp `.xmp` do nhóm tự tạo (REA-01) và đo hộp đen bằng render ảnh thử (REA-02); SHALL KHÔNG dùng SDK/mã/thư viện độc quyền, không dịch ngược binary, không giải mã bảng nhị phân không công bố; mọi giá trị `transform` khác `id` có ghi nguồn trong `contracts/clean-room-sources.md`. | Hiến chương 9, `13-open-source/03` |
| REQ-L02-19 | Ubiquitous | Preset nhập SHALL có: `name = PresetName::Text` lấy từ `crs:Name` (`rdf:Alt` ưu tiên `vi` → `x-default` → mục đầu → tên tệp không đuôi, cắt ≤ 80 ký tự; `en` nếu có và khác `vi`); `id = "x_" + 16 hex đầu blake3` của nội dung chuẩn hóa (nhập lại cùng tệp không nhân bản — chính sách `DuplicatePolicy::Ask` trả trạng thái trùng để UI hỏi Thay thế / Giữ cả hai); thư mục = `crs:Group` đã chuẩn hóa theo `PresetLibrary::validate_folder` nếu có; `provenance = Provenance { source: ImportXmp, ..default }` (khớp L01 `deny_unknown_fields`); tên tệp gốc (không đường dẫn) lưu ở `extra.xmp_file_name`, `crs:Copyright`/`ContactInfo` (≤ 200 ký tự) ở `extra.xmp_copyright`, `accuracy`/`unsupported_count` ở `extra.xmp_accuracy`/`extra.xmp_unsupported_count`; không lưu đường dẫn tuyệt đối. | FR-122, REQ-L01-01, REQ-L01-26 |
| REQ-L02-20 | Event | WHEN người dùng chọn nhiều tệp hoặc một thư mục, hệ thống SHALL nhập ở job nền (`preset_import_xmp_batch`, sự kiện `job://progress` với `kind = "preset.import_xmp"` sau CHG cộng thêm SPEC-F04 REQ-F04-21), hủy được, tệp lỗi không dừng cả lô, kết thúc bằng `job://done` mang tóm tắt gọn ≤ 16 KB (REQ-F04-08) và lệnh `preset_import_xmp_batch_result(jobId)` trả danh sách mục + `ImportReport` từng tệp. | FR-122, SPEC-F04 REQ-F04-08/10/21 |
| REQ-L02-21 | Unwanted | IF tệp là `.lrtemplate`, `.dcp`, `.dcpx`, hoặc `.xmp` không chứa `crs:*` (sidecar ảnh không có cài đặt, XMP chỉ metadata) THEN hệ thống SHALL từ chối với `E_PRESET_INVALID{reason}` và UI hiển thị key riêng (`common.xmp_import.error.{lrtemplate,dcp,no_settings}`) giải thích định dạng chưa hỗ trợ. | Hiến chương 7.2, DEC-011 |
| REQ-L02-23 | Ubiquitous | Phân tích + ánh xạ một tệp ≤ 64 KiB SHALL ≤ 20 ms p95 (Tier B, một luồng); nhập lô 100 tệp SHALL ≤ 3 s không chặn UI. | NFR-004 (UI không chặn) |
| REQ-L02-24 | Ubiquitous | Mọi chuỗi báo cáo/lỗi SHALL qua key i18n vi/en tuân thủ `locale.schema.json` (SPEC-F05): chuỗi đơn ở `common.xmp_import.*` (độ sâu ≤ 4 đoạn), tool-leaf 4 trường ở `preset.import.{xmp,badge_xmp}`; tên trường `crs` gốc hiển thị như dữ liệu (không dịch). | NFR-057, DEC-007, SPEC-F05 |

**Hoãn sau v1** (giữ ID để truy vết; không triển khai hay kiểm ở v1, mở lại qua CHG sau v1):

| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L02-22 | Optional | **Hoãn sau v1.** WHERE cờ `xmp-export` được mở lại sau v1 (FR-121), lệnh xuất `.xmp` SHALL ghi các path có mục ngược khả nghịch trong bảng (`invertible = true`), bỏ path khác vào báo cáo xuất; nhập lại tệp vừa xuất SHALL cho tham số sai khác ≤ 1e-3 (đơn vị đã chuẩn hóa); tệp SHALL có `crs:Version`/`crs:ProcessVersion` hiện hành theo bảng và không chứa thương hiệu bên thứ ba ngoài namespace bắt buộc. | FR-121, US-046, IMP-IO-010, TC-UNIT-PRESET-015 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L02-01** (REQ-L02-01, 02)
  - Given cùng một preset viết 4 dạng (thuộc tính, phần tử, tiền tố `crs1:`, có/không `x:xmpmeta`), When nhập, Then 4 `PresetFile` canonical bằng nhau; Given 25 tệp độc (XXE `file:///`, billion laughs, sâu 100, 5 MiB, UTF-32, thẻ không đóng), Then `E_PRESET_INVALID` đúng `reason`, không truy cập tệp ngoài (kiểm bằng sandbox FS), không panic; fuzz `xmp_parse` 1 h sạch.
  - Kiểm chứng: TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001
- **AC-L02-02** (REQ-L02-03, 04)
  - Given `xmp_map.toml` có một `target` không tồn tại hoặc là `geometry.crop.x` (`never`), When CI chạy, Then fail với thông báo chỉ dòng; Given tệp chỉ có `Exposure2012` và `HueAdjustmentOrange`, When nhập, Then preset chỉ có 2 path, `groups = {tone, color}`, mọi lá số nguyên là JSON integer hợp lệ `load_preset`, áp lên ảnh không đổi path khác (bit-identical).
  - Kiểm chứng: TC-UNIT-XMP-002, TC-UNIT-XMP-003
- **AC-L02-03** (REQ-L02-05, 06)
  - Given tệp có Temperature 5200, Tint +12, WhiteBalance Custom, Exposure2012 +0.35, Contrast2012 +20, Highlights2012 −60, Shadows2012 +40, Whites2012 +10, Blacks2012 −15, Texture +10, Clarity2012 −5, Dehaze 8, Vibrance 15, Saturation −10, When nhập, Then `wb{mode:custom, temp_k:5200, tint:12}` (nhóm `wb`), các path tương ứng đúng giá trị, báo cáo phân loại exposure/temp = exact, phần còn lại = approx; Given chỉ có `IncrementalTemperature = +20`, Then `wb.relative = {temp_mired_delta: −60, tint_delta: 0}`; Given `WhiteBalance = As Shot`, Then không có path `wb` và không giảm coverage.
  - Kiểm chứng: TC-UNIT-PRESET-007, TC-UNIT-PRESET-008, TC-UNIT-XMP-004
- **AC-L02-04** (REQ-L02-07)
  - Given `ToneCurvePV2012 = [0,0; 64,50; 192,210; 255,255]`, Red identity, Blue có x trùng sau làm tròn `1e-4`, When nhập, Then `curve.rgb` = điểm ÷255 làm tròn `1e-4` đúng thứ tự, `curve.r` vắng, `curve.b` giữ điểm sau khi x trùng (SPEC-P06 §7), mảng > 16 điểm lấy mẫu lại còn 16 điểm; `ParametricShadowSplit = 25` (hai split còn lại vắng) ⇒ `splits = [0.25, 0.5, 0.75]`; `ToneCurveName2012 = "Strong Contrast"` không có điểm ⇒ `unsupported`.
  - Kiểm chứng: TC-UNIT-PRESET-009
- **AC-L02-05** (REQ-L02-08, 09)
  - Given đủ 24 trường HSL và cả `SplitToning*` lẫn `ColorGrade*` khác nhau, When nhập, Then 24 path `hsl.*` đúng; grading lấy theo `ColorGrade*`, báo cáo có mục `info` trùng split toning; Given chỉ `SplitToning*`, Then `grading.shadows/highlights/balance` đúng.
  - Kiểm chứng: TC-UNIT-PRESET-010, TC-UNIT-PRESET-011
- **AC-L02-06** (REQ-L02-10, 11, 12, 13)
  - Given tệp có Sharpness 40, GrainSize 25, GrainFrequency 50, PostCropVignetteAmount −20, PostCropVignetteHighlightContrast 30, PostCropVignetteStyle 1, ConvertToGrayscale True, LensProfileEnable 1, `CameraProfile`, `Look` có `Table_*`, `RedHue`, `LensManualDistortionAmount`, `MaskGroupBasedCorrections`, `crs:FutureField2030`, `Clarity2012 = 250`, When nhập, Then `sharpen.amount = 40`, `effects.vignette.highlights = 30`, `PostCropVignetteStyle` vào `approximated` (không tạo path ngoài schema), grain/vignette map đúng, `saturation = −100`, `lens.enable` thuộc nhóm `optics`; `unsupported` liệt kê CameraProfile, Look (kèm tên look), RedHue, LensManualDistortionAmount, mask; `unknown` có FutureField2030 và `extra.xmp_unknown` giữ nguyên; `Clarity2012` kẹp 100 + `clamped`; không có lỗi.
  - Kiểm chứng: TC-UNIT-PRESET-012, TC-UNIT-XMP-005
- **AC-L02-07** (REQ-L02-14, 15, 16)
  - Given bộ XMP-SET (≥ 30 tệp tự tạo), When nhập, Then `coverage` trung bình ≥ 90 %, min ≥ 75 %, mỗi báo cáo có đủ các nhóm; Given tệp PV2010 chỉ có `Exposure`, `FillLight`, Then không map (0 path, không ghi tệp rỗng), `accuracy = low`, `unsupported` có `legacy_process`.
  - Kiểm chứng: TC-INT-XMP-001, TC-UNIT-XMP-006
- **AC-L02-08** (REQ-L02-17)
  - Given bộ tham chiếu được Legal duyệt bằng văn bản (≥ 10 ảnh × ≥ 10 preset không unsupported), When render LiteRAW Amount 100 và so với bản xuất tham chiếu (sRGB 16-bit, cùng crop), Then ΔE00 trung bình ≤ 3 (trung bình các cặp), báo cáo theo nhóm slider được lưu làm artifact; Given chưa có bộ được duyệt, Then test đánh dấu `skipped(license)` và verification ghi BLK-005.
  - Kiểm chứng: TC-GOLD-XMP-001
- **AC-L02-09** (REQ-L02-18)
  - Given repo, When chạy kiểm tra clean-room (rà dependency, chuỗi bảng `transform` có cột nguồn, không binary Adobe trong `resources/`), Then mọi mục bảng có nguồn thuộc danh sách §2 của `contracts/clean-room-sources.md`; review Legal ký trong verification.
  - Kiểm chứng: TC-UNIT-XMP-007
- **AC-L02-10** (REQ-L02-19, 20, 21, 24)
  - Given thư mục 100 `.xmp` (3 hỏng, 2 `.lrtemplate`, 1 sidecar không cài đặt), When nhập thư mục, Then 94 preset trong thư mục theo `crs:Group` (đã chuẩn hóa), tên từ `crs:Name` (vi có dấu đúng), `provenance.source = import_xmp`, job có tiến độ và hủy được, `job://done` ≤ 16 KB, `preset_import_xmp_batch_result` trả báo cáo tổng 94/6 với lý do riêng từng loại bằng vi và en; nhập lại cùng tệp với `DuplicatePolicy::Ask` ⇒ trả trạng thái trùng để hỏi Thay thế / Giữ cả hai.
  - Kiểm chứng: TC-E2E-XMP-001, TC-INT-XMP-002
- **AC-L02-12** (REQ-L02-23)
  - Given tệp 64 KiB và lô 100 tệp trên máy Tier B, When đo, Then một tệp ≤ 20 ms p95, lô ≤ 3 s, UI frame time không vượt NFR-004 trong lúc nhập.
  - Kiểm chứng: TC-PERF-XMP-001
- **AC-L02-11** (REQ-L02-22, **hoãn sau v1**)
  - Given cờ `xmp-export` được mở lại sau v1 và preset có tone/HSL/curve/grading, When xuất rồi nhập lại, Then mọi path `invertible` sai khác ≤ 1e-3; path không khả nghịch (look LUT, retouch) liệt kê trong báo cáo xuất; tệp mở được trong Lightroom Classic (kiểm thủ công, ghi bằng chứng).
  - Kiểm chứng khi mở lại: TC-UNIT-PRESET-015, TC-E2E-XMP-002

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Parse + map 1 tệp ≤ 64 KiB | ≤ 20 ms p95 (Tier B) | criterion `xmp_import` |
| Lô 100 tệp | ≤ 3 s, UI không chặn | E2E perf |
| Coverage XMP-SET | trung bình ≥ 90 %, min ≥ 75 % | TC-INT-XMP-001 |
| Độ giống so với LR (bộ được phép) | ΔE00 mean ≤ 3 (NFR-036, DEC-094) | TC-GOLD-XMP-001 |
| Fuzz `xmp_parse` | 1 h không crash/OOM; RSS ≤ 64 MB | cargo-fuzz nightly |
| Round-trip xuất/nhập (hoãn sau v1) | ≤ 1e-3 | TC-UNIT-PRESET-015 |

## 6. UX, i18n, tooltip, hướng dẫn
- Lối vào: thư viện preset (`PresetBrowser.svelte`) → nút "Nhập…" (`preset.import.xmp` đã có) nhận `.xmp`, nhiều tệp, thư mục (và vẫn điều phối `.literaw-preset.json`/`.literaw-pack` sang lệnh L01); kéo-thả tệp `.xmp` vào vùng `data-drop="preset"` (tải `ImportReportDialog` bằng `import()` động để giữ ngân sách initial shell JS).
- Hộp thoại báo cáo `ImportReportDialog`: tóm tắt 1 dòng, 4 tab (Đã nhập / Xấp xỉ / Không hỗ trợ / Khác), mỗi dòng: tên dễ hiểu + `crs` gốc (font mono) + giá trị; nút "Sao chép báo cáo" (văn bản thuần, không đường dẫn).
- Thẻ preset nhập (`id` bắt đầu bằng `x_`): nhãn chữ "Nhập từ .xmp" (`preset.import.badge_xmp`) + biểu tượng thông tin khi `extra.xmp_accuracy = "low"` hoặc `extra.xmp_unsupported_count > 0` (đọc qua `preset_get` của L01, không đổi `PresetSummary`).
- Key tuân thủ `locale.schema.json` (SPEC-F05 — `preset.*` chỉ chứa tool-leaf 4 trường độ sâu 3; chuỗi đơn ở `common.*` độ sâu ≤ 4 đoạn):
  - Tool-leaf mới (4 trường vi/en, `tooltip_short` ≤ 80 ký tự — DEC-010): `preset.import.badge_xmp` (`preset.import.xmp` đã có; `preset.export.xmp` hoãn sau v1).
  - Chuỗi đơn mới (vi trước, en cùng PR): `common.xmp_import.report.{title,summary,mapped,approximated,unsupported,unknown,clamped,invalid,info,copy,copied,batch_summary,duplicate_title,duplicate_body,replace,keep_both}`, `common.xmp_import.field.{basic,wb,curve,hsl,grading,detail,effects,lens,profile,calibration,mask,geometry,other}`, `common.xmp_import.note.{approx_tone,approx_hsl_center,grayscale_desat,legacy_process,profile_table,look_table,mask_later,vignette_style_fixed,named_curve,split_toning_overridden,calibration_unsupported,manual_optics_unsupported,retouch_image_specific,crop_never,nr_extra_unsupported}`, `common.xmp_import.error.{lrtemplate,dcp,no_settings,too_large,unsafe_xml,too_deep,too_many_nodes,encoding,malformed}`.
- Guide: cập nhật mục có sẵn `09-preset-va-ngu-canh#nhap-xmp-lut` (đồng bộ vi và en) — giải thích "xấp xỉ" là gì, vì sao profile/Look không nhập được, cách nhập thư mục và đọc báo cáo.

## 7. Dữ liệu & hợp đồng
- `contracts/xmp-map.md` — bảng ánh xạ cho người (exact/approx/unsupported, transform, ghi chú, nguồn), `COMMON_SET`.
- `contracts/xmp_map.sample.toml` — mẫu định dạng `xmp_map.toml` v1 (một phần).
- `contracts/xmp_types.rs` — `XmpDoc`, `MapEntry`, `MapKind`, `Transform` (gồm `PiecewiseLinear`), `ImportReport`, `ReportField`, `Accuracy`, `DuplicatePolicy`, `PresetImportXmpResponse`, `BatchImportDoneSummary`, `BatchImportResult`, giới hạn.
- `contracts/clean-room-sources.md` — danh sách nguồn được phép/cấm, quy trình REA-01/REA-02, nhật ký nguồn cho từng transform.
- IPC mới (cộng thêm, không đổi chữ ký `preset_import_file` hay `preset_export` của SPEC-L01; cùng tauri-specta `camelCase`, tăng minor `apiVersion` theo REQ-F04-20):
  - `preset_import_xmp({path, onDuplicate?}) → PresetImportXmpResponse`
  - `preset_import_xmp_batch({paths, onDuplicate?}) → JobId` (cần CHG cộng thêm `JobKind::PresetImportXmp` `"preset.import_xmp"` cho SPEC-F04 REQ-F04-21 trước T-L02-05)
  - `preset_import_xmp_batch_result({jobId}) → BatchImportResult` (giữ `job://done.summary` ≤ 16 KB theo REQ-F04-08)
  - Lỗi chỉ dùng mã có sẵn của SPEC-F04: `E_PRESET_INVALID{reason, pointer}`, `E_INVALID_ARG`, `E_NOT_FOUND`, `E_PERMISSION`, `E_CANCELLED`, `E_UNKNOWN` (key `common.error.<code>`, DEC-011/154).
  - Xuất `.xmp` (`preset_export` format `xmp` / `preset_export_xmp`): hoãn sau v1 (FR-121).

## 8. Rủi ro & phụ thuộc
- RISK-006 (khác biệt so với LR) — giảm bằng phân loại approx minh bạch, hiệu chỉnh `transform` bằng REA-02 (đặc biệt `tint_table`, `IncrementalTemperature`, `GrainFrequency`), golden theo nhóm khi được phép.
- BLK-005 (license bộ tham chiếu/Lightroom) — golden NFR-036 (`TC-GOLD-XMP-001`) có điều kiện Legal duyệt bằng văn bản; không chặn phát hành import v1 (coverage ≥ 90 % trên XMP-SET tự tạo là cổng v1).
- CHG cộng thêm cho `SPEC-F04` (`JobKind::PresetImportXmp`): bắt buộc duyệt trước khi hiện thực `T-L02-05`.
- Phụ thuộc: L01 (`PresetFile`, `PresetLibrary`, `rule_of`, `WbOverlay::Relative`), P02 `params.schema.json` (đã có `effects.vignette.highlights` từ CHG-0097), P05 (WB `Duv = −tint/3000`), P06 §7 (chuẩn hóa curve), L03 (vignette v1 cố định exposure), F04 (Job/IPC/error codes), F05 (`locale.schema.json`).

## 9. Câu hỏi mở (phải rỗng trước Approved)
> Đóng theo ủy quyền của chủ dự án (`CHG-0107`). Phạm vi v1 tập trung hoàn thiện nhập `.xmp` (FR-120); tính năng không cần cho v1 được hoãn.

- [x] Q1 — Số phiên bản `crs:ProcessVersion` cho PV2012 → **Chốt (CHG-0107):** không lọc bằng ngưỡng số `ProcessVersion < 11.0` (PV2012 thực tế có `"6.7"`, `"10.0"`, `"11.0"`, `"15.4"`…); nhận diện họ PV cũ theo sự có mặt của các trường không hậu tố `2012` (`Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity`, `ToneCurve`, `ToneCurveName`) khi không có trường `*2012` tương ứng; ghi nguyên văn `crs:ProcessVersion` vào `ImportReport.process_version` và xác minh bằng REA-01 (T-L02-01). Cập nhật `06_DATA_MODEL_FORMATS.md` §4 ghi vào đợt đồng bộ tài liệu / CHG đề xuất ở T-L02-10.
- [x] Q2 — Thang `Sharpness` (scale 100/150 vs 1:1) → **Chốt (CHG-0107):** ánh xạ **1:1** (`id`, kẹp `[0, 150]`, loại `approx`) khớp `params.schema.json` (`/sharpen/amount` có khoảng `0..150`, `default: 40`). Đề xuất cập nhật `06_DATA_MODEL_FORMATS.md` §4 ở T-L02-10.
- [x] Q3 — Mâu thuẫn `TC-UNIT-PRESET-012` (`GrainSize`/`LensProfileEnable` là unsupported) → **Chốt (CHG-0107):** giữ ánh xạ `GrainSize → effects.grain.size` và `LensProfileEnable → lens.enable` (`optics` opt-in) theo P02/L01; `TC-UNIT-PRESET-012` kiểm các trường thực sự `unsupported` (`CameraProfile`, `Look`/`Table_*`, `RedHue`, `LensManualDistortionAmount`, `MaskGroupBasedCorrections`). Đề xuất cập nhật `02_UNIT_TEST_PLAN.md` ở T-L02-10.
- [x] Q4 — Thang `Tint` của LR so với `wb.tint` (`Duv = −tint/3000`, Q-P05-05) → **Chốt (CHG-0107):** dùng bảng nội suy tuyến tính từng đoạn `tint_table` (`Transform::PiecewiseLinear`) dữ liệu hóa trong `xmp_map.toml`, đối xứng lẻ, kẹp `±150`, khởi tạo đồng nhất `[ƯỚC LƯỢNG]` và hiệu chỉnh bằng đo hộp đen REA-02 trên ColorChecker trong verification (khớp Q-P05-05 đã chốt của SPEC-P05; chỉ cập nhật dữ liệu bảng + nhật ký `clean-room-sources.md` §4, không sửa mã).
- [x] Q5 — Nhập mask cục bộ (`MaskGroupBasedCorrections`, gradient/radial/brush) → **Chốt (CHG-0107):** **hoãn sau v1** (phạm vi hoàn thành v1 trước); mọi trường mask giữ ở `unsupported` (`common.xmp_import.note.mask_later`). Khi mở lại sau v1 sẽ thực hiện qua CHG hoặc spec riêng.
- [x] Q6 — Legal (BLK-005): dùng bản xuất Lightroom tự render làm golden NFR-036 → **Chốt (CHG-0107):** giữ `REQ-L02-17` / `TC-GOLD-XMP-001` **có điều kiện bắt buộc Legal duyệt bằng văn bản (BLK-005)**; không commit bản render tham chiếu vào repo; thiếu xác nhận thì test `skipped(license)` và không chặn phát hành v1 (coverage ≥ 90 % trên XMP-SET tự tạo là cổng v1). Nếu Legal không cho phép đối chiếu tự động bản xuất LR, NFR-036 chuyển sang đánh giá thị giác nội bộ và ghi nhận trong `verification.md`.
- [x] Q7 — IMP-IO-009 (`ΔE ≤ 6`) vs NFR-036 (`ΔE ≤ 3`) → **Chốt (CHG-0107, theo DEC-094):** lấy **ΔE00 trung bình ≤ 3** theo NFR-036 (trên preset có `unsupported = ∅`, có điều kiện BLK-005); số liệu theo từng nhóm slider dùng để chẩn đoán và hiệu chỉnh `transform`; `IMP-IO-009` sửa ở đợt đồng bộ tài liệu.
- [x] Q8 — `ConvertToGrayscale` (`look.bw` vs `saturation = −100`) và `GrayMixer*` → **Chốt (CHG-0107):** không mở CHG thêm `look.bw`/trộn kênh B&W vào P02 trong v1; giữ `ConvertToGrayscale = True → saturation = −100` (`approx`, `grayscale_desat`) và giữ `GrayMixer*` trong `unsupported` (hoãn sau v1). Cập nhật `06_DATA_MODEL_FORMATS.md` §4 ở T-L02-10.
- [x] Q9 — `PostCropVignetteStyle` và `PostCropVignetteHighlightContrast` theo SPEC-L03 → **Chốt (CHG-0107, khớp SPEC-L03/CHG-0096/CHG-0097):** `PostCropVignetteHighlightContrast` ánh xạ trực tiếp sang `effects.vignette.highlights` (`approx`, đã có trong `params.schema.json`); `effects.vignette.style` không có ở v1 (SPEC-L03 dùng tối góc exposure cố định, hoãn kiểu Paint Overlay), nên `PostCropVignetteStyle` không ghi path đích và đi vào `approximated` với ghi chú `common.xmp_import.note.vignette_style_fixed`.
