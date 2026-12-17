---
id: SPEC-L02
title: "Nhập preset Lightroom/ACR `.xmp` — parser RDF/XML an toàn, bảng ánh xạ `crs:*` → tham số LiteRAW dữ liệu hóa (`xmp_map.toml`: exact/approx/unsupported + phép biến đổi), báo cáo nhập (đã map, xấp xỉ, không hỗ trợ, lạ, bị kẹp), golden so với bản render tham chiếu khi được phép, clean-room chỉ từ đặc tả XMP công khai"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Tech Lead (A/R) · Imaging Lead (C — ý nghĩa xấp xỉ từng slider) · Legal (C — clean-room, bộ tham chiếu) · QA (C — bộ XMP-SET, golden) · UX (C — báo cáo nhập)
refs:
  fr: [FR-120, FR-121, FR-122]
  us: [US-038, US-046]
  nfr: [NFR-004, NFR-029, NFR-032, NFR-036, NFR-046, NFR-056, NFR-057]
  br: [BR-003, BR-005]
  imp: [IMP-IO-009, IMP-IO-010, IMP-SEC-003, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-012, DEC-013, DEC-019]
  risk: [RISK-006]
  blk: [BLK-005]
  depends: [SPEC-L01, SPEC-P02, SPEC-P05, SPEC-P06, SPEC-P07, SPEC-P09, SPEC-P10, SPEC-L03, SPEC-F04]
  consumers: [SPEC-L04, SPEC-U03]
---
# SPEC-L02 — Nhập preset Lightroom/ACR `.xmp`

> Thuật ngữ: Concept Clarity §2 (Preset = tập tham số). Hiến chương 9 (clean-room — **không** dùng mã/SDK/bảng nhị phân độc quyền của Adobe; chỉ đặc tả công khai và tệp do nhóm tự tạo), 12 (parser an toàn), 7.2 (mô tả trung thực: nói rõ "xấp xỉ"). Preset đích là `PresetFile` của **SPEC-L01** (overlay, nhóm, `provenance.source = import_xmp`). Thang/đơn vị tham số đích: SPEC-P02 `params.schema.json`. WB: SPEC-P05 (REQ-P05-02, Duv = −tint/3000). Curve: SPEC-P06 §7 (điểm 0–255 → 0–1). HSL/grading: SPEC-P07. Sharpen/NR: SPEC-P09. Lens: SPEC-P10. Grain/vignette: SPEC-L03 (đề xuất mở rộng `effects.vignette.style`). Nguồn thiết kế: `04-architecture/06_DATA_MODEL_FORMATS.md` §4 (bảng phác — spec này thay thế phần sai, §9), `08-qa/02_UNIT_TEST_PLAN.md` TC-UNIT-PRESET-007…015, playbook REA (REA-01 tự tạo tệp, REA-02 dò slider hộp đen).

## 1. Bối cảnh & mục tiêu
Người dùng VN/CN đã sở hữu hàng trăm preset Lightroom (mua, tải, tự làm). Nhập được `.xmp` là điều kiện chuyển sang LiteRAW (US-038, RISK-006 "khác biệt so với LR"). Mục tiêu: (1) đọc an toàn mọi `.xmp` preset của LR Classic/ACR (dạng thuộc tính hoặc phần tử, namespace tiền tố khác nhau); (2) ánh xạ **≥ 90 % tham số phổ biến** (FR-120) sang tham số LiteRAW bằng **bảng dữ liệu** có phân loại `exact` / `approx` / `unsupported` và phép biến đổi minh bạch; (3) **báo cáo trung thực** cho người dùng cái gì đã map, cái gì chỉ xấp xỉ, cái gì bỏ qua; (4) đo độ giống bằng golden so với bản xuất Lightroom **chỉ khi bộ tham chiếu được phép** (NFR-036, BLK-005).

Người hưởng lợi: photographer chuyển từ Lightroom, Trend Curator (chuyển preset nguồn sang pack L04), SPEC-L01 (nhận `PresetFile`).

## 2. Phạm vi
- **Trong phạm vi:**
  - Parser XMP (RDF/XML, ISO 16684-1): thuộc tính ≡ phần tử, `rdf:Seq`/`rdf:Alt`/`rdf:Bag`/`rdf:li`, `x:xmpmeta` có hoặc không, nhận diện namespace `crs` theo URI `http://ns.adobe.com/camera-raw-settings/1.0/` (không theo tiền tố); giới hạn an toàn, không DTD/entity.
  - `xmp_map.toml` (dữ liệu, có version) + `contracts/xmp-map.md` (bảng cho người): cơ bản (exposure, tone), presence, WB (tuyệt đối + tăng dần), curve PV2012 + RGB + parametric, HSL 8 dải, split toning / color grading, sharpen, NR, vignette sau crop, grain, lens profile (nhóm `optics` opt-in), grayscale (xấp xỉ).
  - Danh sách `unsupported` có chủ đích (profile/look/bảng màu nhị phân, calibration, mask, spot heal, upright, crop…) và `unknown` (không có trong bảng).
  - `ImportReport` + UI báo cáo; nhập một tệp, nhiều tệp, thư mục (job có tiến độ); tên/nhóm từ `crs:Name`/`crs:Group`.
  - Bộ kiểm thử XMP-SET (≥ 30 tệp tự tạo), fuzz `xmp_parse`, golden TC-GOLD-XMP-001 có điều kiện license.
  - Xuất `.xmp` (FR-121, v1) **sau cờ** `xmp-export`: chỉ tập `exact` + `approx` khả nghịch, round-trip.
- **Ngoài phạm vi (Out of scope):**
  - Giải mã/tái tạo profile, Look, `crs:RGBTable`, `crs:Table_*`, `crs:LookTable` (dữ liệu nhị phân/định dạng không công bố — DEC đề xuất L-12) — chỉ báo "không hỗ trợ" + tên.
  - Nhập mask cục bộ (`MaskGroupBasedCorrections`, gradient, radial, brush) — để sau SPEC-M01 (Q5).
  - Nhập sidecar `.xmp` của ảnh (cài đặt từng ảnh, crop, spot heal) — chỉ preset.
  - `.lrtemplate` (Lua cũ), `.dcp`, `.dcpx`, profile `.xmp` (`crs:PresetType = Look` có `crs:Table_*` chỉ nhập slider kèm, xem REQ-L02-10), catalog `.lrcat`.
  - Mô phỏng thuật toán Lightroom (pixel-exact) — chỉ xấp xỉ theo hành vi công khai; NFR-036 là ngưỡng thống kê.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L02-01 | Ubiquitous | Parser SHALL đọc XMP RDF/XML với thuộc tính và phần tử con tương đương (`crs:Exposure2012="+0.50"` ≡ `<crs:Exposure2012>0.50</crs:Exposure2012>`), `rdf:Seq/Alt/Bag/li`, `rdf:Description` nhiều khối, có/không `x:xmpmeta`/`<?xpacket?>`; nhận namespace theo URI, không theo tiền tố; số theo dạng XMP Real/Integer (dấu `+` tùy chọn, dấu chấm thập phân, không locale). | FR-120, TC-UNIT-PRESET-013 |
| REQ-L02-02 | Unwanted | IF tệp > 1 MiB, độ sâu > 64, > 10 000 nút, có `<!DOCTYPE`/`<!ENTITY`, mã hóa không phải UTF-8/UTF-16 có BOM, hoặc XML không hợp lệ THEN parser SHALL từ chối với `E_PRESET_INVALID{reason:"xmp_*", pointer}` không panic, không đọc tệp/URL ngoài, không mở rộng entity; target fuzz `xmp_parse` SHALL chạy 1 h nightly sạch. | Hiến chương 12, IMP-SEC-003, NFR-032, TC-UNIT-PRESET-014 |
| REQ-L02-03 | Ubiquitous | Ánh xạ SHALL được dữ liệu hóa trong `resources/xmp/xmp_map.toml` (version, mỗi mục: `crs`, `target` path P02, `kind ∈ {exact, approx, unsupported, metadata}`, `transform`, `note_key`); không có tên trường `crs:*` cứng trong code ngoài bảng; CI SHALL kiểm mọi `target` tồn tại trong schema P02, có lớp preset ≠ `never` (L01) và `transform` thuộc tập cho phép. | IMP-IO-009, DEC-012 |
| REQ-L02-04 | Ubiquitous | Preset nhập SHALL là preset **một phần**: chỉ trường có mặt trong tệp mới sinh overlay (L01 REQ-L01-02); trường vắng không sinh giá trị mặc định; `groups` của preset suy ra từ nhóm các path được map (L01 `contracts/amount-rules.md`). | FR-123, BR-006 |
| REQ-L02-05 | Ubiquitous | Các trường cơ bản SHALL map theo bảng `contracts/xmp-map.md` §2: `Exposure2012 → exposure.ev` (exact, kẹp ±5), `Contrast2012/Highlights2012/Shadows2012/Whites2012/Blacks2012 → tone.*` (approx, 1:1), `Texture/Clarity2012/Dehaze → presence.*` (approx, 1:1), `Vibrance/Saturation → vibrance/saturation` (approx, 1:1). | FR-120, TC-UNIT-PRESET-007, TC-UNIT-PRESET-008 |
| REQ-L02-06 | Ubiquitous | WB SHALL map: `WhiteBalance = As Shot` → không overlay WB; `Auto` → `wb.mode = auto`; `Custom` với `Temperature/Tint` → `wb.mode = custom`, `temp_k` (exact, kẹp 2000–50000), `tint` (approx, qua `tint_table` dữ liệu hóa — mặc định đồng nhất, kẹp ±150, Q4/Q-P05-05); `IncrementalTemperature/IncrementalTint` (preset cho ảnh không RAW) → WB tương đối L01 (`temp_mired_delta = −3·v`, `tint_delta = v`, approx [ƯỚC LƯỢNG]); mọi WB thuộc nhóm `wb` opt-in (L01 REQ-L01-09). | FR-120, REQ-P05-02 |
| REQ-L02-07 | Ubiquitous | Curve SHALL map `ToneCurvePV2012`, `ToneCurvePV2012Red/Green/Blue` (Seq "x, y" 0–255) → `curve.rgb/r/g/b` qua chuẩn hóa P06 §7 (÷255, sắp theo x, gộp x trùng, đảm bảo 2 điểm đầu-cuối); đường identity (0,0)(255,255) → không overlay; `ToneCurveName2012` khác `Linear` mà không có điểm → báo `unsupported` (preset đường cong theo tên); `ParametricShadows/Darks/Lights/Highlights → curve.parametric.*` (approx 1:1), `ParametricShadowSplit/MidtoneSplit/HighlightSplit → curve.parametric.splits` (÷100). | FR-120, TC-UNIT-PRESET-009 |
| REQ-L02-08 | Ubiquitous | HSL SHALL map `HueAdjustment*/SaturationAdjustment*/LuminanceAdjustment*` cho 8 dải Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta → `hsl.<band>.h/s/l` (approx, 1:1; tâm dải khác nhau ghi trong `note_key`). | FR-120, TC-UNIT-PRESET-010 |
| REQ-L02-09 | Ubiquitous | Grading SHALL map `ColorGrade{Shadow,Midtone,Highlight,Global}{Hue,Sat,Lum}`, `ColorGradeBlending` → `grading.{shadows,mids,highlights,global}.{h,s,l}`, `grading.blending`; `SplitToning{Shadow,Highlight}{Hue,Saturation}`, `SplitToningBalance` → `grading.{shadows,highlights}.{h,s}`, `grading.balance`; khi tệp có cả hai họ, giá trị `ColorGrade*` SHALL thắng (họ mới hơn) và trùng lặp được ghi `info` trong báo cáo. | FR-120, TC-UNIT-PRESET-011 |
| REQ-L02-10 | Ubiquitous | Các trường sau SHALL map approx: `Sharpness/SharpenRadius/SharpenDetail/SharpenEdgeMasking → sharpen.amount/radius/detail/mask` (1:1, cùng thang 0–150 — DEC đề xuất L-13), `LuminanceSmoothing/LuminanceNoiseReductionDetail/ColorNoiseReduction → denoise.luma/luma_detail/chroma`, `PostCropVignette{Amount,Midpoint,Feather,Roundness} → effects.vignette.*`, `PostCropVignetteStyle` → `effects.vignette.style` (WHERE L03 có trường này; nếu không, ghi approx), `GrainAmount/GrainSize/GrainFrequency → effects.grain.amount/size/roughness` (Frequency → roughness = 100 − v, [ƯỚC LƯỢNG]), `LensProfileEnable/LensProfileDistortionScale/LensProfileVignettingScale → lens.enable/distortion/vignette` (nhóm `optics` opt-in); `ConvertToGrayscale = True` → `saturation = −100` (approx; ghi chú "trắng đen bằng giảm bão hòa, không có trộn kênh"). | FR-120 |
| REQ-L02-11 | Unwanted | IF tệp chứa trường thuộc danh sách `unsupported` (`CameraProfile`, `Look`, `RGBTable`, `Table_*`, `LookTable`, `ProfileName`; calibration `ShadowTint`, `{Red,Green,Blue}{Hue,Saturation}`; `GrayMixer*`; mask `MaskGroupBasedCorrections`, `GradientBasedCorrections`, `CircularGradientBasedCorrections`, `PaintBasedCorrections`; `RetouchInfo`, `RedEyeInfo`; `LensManual*`, `Defringe*`, `AutoLateralCA`, `Upright*`, `Perspective*`; NR phụ `LuminanceNoiseReductionContrast`, `ColorNoiseReductionDetail`, `ColorNoiseReductionSmoothness`; `Crop*`) THEN importer SHALL bỏ qua trường, không lỗi, ghi vào `unsupported` kèm tên (và `crs:Look/Name` nếu có) để UI liệt kê. | FR-120, TC-UNIT-PRESET-012, Hiến chương 7.2 |
| REQ-L02-12 | Unwanted | IF có trường `crs:*` không có trong bảng (kể cả trường của phiên bản LR mới) THEN importer SHALL ghi vào `unknown` (tên + giá trị rút gọn ≤ 64 ký tự) và giữ nguyên văn trong `extra.xmp_unknown` của preset; không lỗi. | Hiến chương 12.2 |
| REQ-L02-13 | Unwanted | IF giá trị ngoài khoảng schema đích hoặc không phân tích được THEN importer SHALL kẹp (ngoài khoảng) hoặc bỏ (không phân tích được) và ghi vào `clamped`/`invalid` với giá trị gốc; không có NaN/Inf nào vào preset. | Hiến chương 4.3 |
| REQ-L02-14 | State | WHILE `crs:ProcessVersion` < phiên bản xử lý 2012 hoặc tệp chỉ có trường họ cũ (`Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity` không hậu tố 2012), importer SHALL không map các trường họ cũ, ghi `unsupported{reason:"legacy_process"}` và gắn `accuracy = low` cho báo cáo. | FR-120, §9 Q1 |
| REQ-L02-15 | Ubiquitous | Mỗi lần nhập SHALL trả `ImportReport {mapped[], approximated[], unsupported[], unknown[], clamped[], invalid[], process_version, coverage, accuracy}`; `coverage = |mapped ∪ approximated ∩ COMMON_SET| / |có mặt ∩ COMMON_SET|` với `COMMON_SET` cố định trong `xmp_map.toml` (≈ 70 trường phổ biến, `contracts/xmp-map.md` §5); UI SHALL hiển thị tóm tắt ("Đã nhập 42 thông số · 9 xấp xỉ · 3 không hỗ trợ") và danh sách mở rộng, mỗi mục có tên dễ hiểu (key i18n) và tên `crs` gốc. | FR-120 AC "báo cáo thông số bỏ qua" |
| REQ-L02-16 | Ubiquitous | Trên bộ XMP-SET (≥ 30 preset do nhóm tự tạo, phủ mọi nhóm slider phổ biến, có cả preset trắng đen, film, split toning), `coverage` trung bình SHALL ≥ 90 % và không tệp nào < 75 %. | FR-120, IMP-IO-009 |
| REQ-L02-17 | Optional | WHERE có bộ tham chiếu được Legal chấp thuận (ảnh RAW license cho phép + bản xuất Lightroom do nhóm tự render bằng bản quyền hợp lệ), golden SHALL đo ΔE00 trung bình ≤ 3 giữa LiteRAW (preset nhập, Amount 100) và bản xuất tham chiếu **chỉ trên preset có `unsupported = ∅`**; kết quả theo từng nhóm slider được báo cáo để hiệu chỉnh `transform`. | NFR-036, BLK-005, §9 Q6 |
| REQ-L02-18 | Ubiquitous | Hiện thực SHALL clean-room: nguồn được phép là đặc tả XMP công khai (ISO 16684-1 / XMP Specification Part 1–3), đặc tả DNG công khai, trang trợ giúp công khai mô tả slider, tệp `.xmp` do nhóm tự tạo (REA-01) và đo hộp đen bằng render ảnh thử (REA-02); SHALL KHÔNG dùng SDK/mã/thư viện độc quyền, không dịch ngược binary, không giải mã bảng nhị phân không công bố; mọi giá trị `transform` có ghi nguồn trong `contracts/clean-room-sources.md`. | Hiến chương 9, `13-open-source/03` |
| REQ-L02-19 | Ubiquitous | Preset nhập SHALL có: tên = `crs:Name` (`rdf:Alt` ưu tiên `x-default`, rồi ngôn ngữ UI), nếu không có thì tên tệp; id `x_` + 16 hex đầu blake3 của nội dung chuẩn hóa (nhập lại cùng tệp không nhân bản — hỏi Thay thế/Giữ cả hai); thư mục = `crs:Group` nếu có; `provenance{source: import_xmp, file_name, copyright: crs:Copyright?}`; không lưu đường dẫn tuyệt đối. | FR-122, REQ-L01-26 |
| REQ-L02-20 | Event | WHEN người dùng chọn nhiều tệp hoặc một thư mục, hệ thống SHALL nhập ở job nền (`job://progress`, kind `preset.import_xmp`), hủy được, tệp lỗi không dừng cả lô, kết thúc bằng báo cáo tổng (số thành công/lỗi/coverage trung bình) và mở được báo cáo từng tệp. | FR-122, SPEC-F04 |
| REQ-L02-21 | Unwanted | IF tệp là `.lrtemplate`, `.dcp`, `.dcpx`, hoặc `.xmp` không chứa `crs:*` (sidecar ảnh không có cài đặt, XMP chỉ metadata) THEN hệ thống SHALL từ chối với key riêng (`preset.import.error.lrtemplate`, `…dcp`, `…no_settings`) giải thích định dạng chưa hỗ trợ. | Hiến chương 7.2 |
| REQ-L02-22 | Optional | WHERE cờ `xmp-export` bật (FR-121, v1), `preset_export_xmp` SHALL ghi các path có mục ngược khả nghịch trong bảng (`invertible = true`), bỏ path khác vào báo cáo xuất; nhập lại tệp vừa xuất SHALL cho tham số sai khác ≤ 1e-3 (đơn vị đã chuẩn hóa); tệp SHALL có `crs:Version`/`crs:ProcessVersion` hiện hành theo bảng và không chứa thương hiệu bên thứ ba ngoài namespace bắt buộc. | FR-121, US-046, IMP-IO-010, TC-UNIT-PRESET-015 |
| REQ-L02-23 | Ubiquitous | Phân tích + ánh xạ một tệp ≤ 64 KiB SHALL ≤ 20 ms p95 (Tier B, một luồng); nhập lô 100 tệp SHALL ≤ 3 s không chặn UI. | NFR-004 (UI không chặn) |
| REQ-L02-24 | Ubiquitous | Mọi chuỗi báo cáo/lỗi SHALL qua key i18n vi/en (`preset.import.report.*`, `preset.import.field.<group>`, `preset.import.note.*`); tên trường `crs` gốc hiển thị như dữ liệu (không dịch). | NFR-057, DEC-007 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L02-01** (REQ-L02-01, 02)
  - Given cùng một preset viết 4 dạng (thuộc tính, phần tử, tiền tố `crs1:`, có/không `x:xmpmeta`), When nhập, Then 4 `PresetFile` canonical bằng nhau; Given 25 tệp độc (XXE `file:///`, billion laughs, sâu 100, 5 MiB, UTF-32, thẻ không đóng), Then `E_PRESET_INVALID` đúng `reason`, không truy cập tệp ngoài (kiểm bằng sandbox FS), không panic; fuzz `xmp_parse` 1 h sạch.
  - Kiểm chứng: TC-UNIT-PRESET-013, TC-UNIT-PRESET-014, TC-UNIT-XMP-001
- **AC-L02-02** (REQ-L02-03, 04)
  - Given `xmp_map.toml` có một `target` không tồn tại hoặc là `geometry.crop.x`, When CI chạy, Then fail với thông báo chỉ dòng; Given tệp chỉ có `Exposure2012` và `HueAdjustmentOrange`, When nhập, Then preset chỉ có 2 path, `groups = {tone, color}`, áp lên ảnh không đổi path khác (bit-identical).
  - Kiểm chứng: TC-UNIT-XMP-002, TC-UNIT-XMP-003
- **AC-L02-03** (REQ-L02-05, 06)
  - Given tệp có Temperature 5200, Tint +12, WhiteBalance Custom, Exposure2012 +0.35, Contrast2012 +20, Highlights2012 −60, Shadows2012 +40, Whites2012 +10, Blacks2012 −15, Texture +10, Clarity2012 −5, Dehaze 8, Vibrance 15, Saturation −10, When nhập, Then `wb{mode:custom, temp_k:5200, tint:12}` (nhóm wb), các path tương ứng đúng giá trị, báo cáo phân loại exposure/temp = exact, phần còn lại = approx; Given `IncrementalTemperature = +20`, Then `temp_mired_delta = −60`; Given `As Shot`, Then không có path `wb`.
  - Kiểm chứng: TC-UNIT-PRESET-007, TC-UNIT-PRESET-008, TC-UNIT-XMP-004
- **AC-L02-04** (REQ-L02-07)
  - Given `ToneCurvePV2012 = [0,0; 64,50; 192,210; 255,255]`, Red identity, Blue có x trùng, When nhập, Then `curve.rgb` = điểm ÷255 đúng thứ tự, `curve.r` vắng, `curve.b` gộp x trùng, đường cong đơn điệu theo P06; `ParametricShadowSplit = 25` ⇒ `splits[0] = 0.25`; `ToneCurveName2012 = "Strong Contrast"` không có điểm ⇒ `unsupported`.
  - Kiểm chứng: TC-UNIT-PRESET-009
- **AC-L02-05** (REQ-L02-08, 09)
  - Given đủ 24 trường HSL và cả `SplitToning*` lẫn `ColorGrade*` khác nhau, When nhập, Then 24 path `hsl.*` đúng; grading lấy theo `ColorGrade*`, báo cáo có mục `info` "trùng split toning"; Given chỉ `SplitToning*`, Then `grading.shadows/highlights/balance` đúng.
  - Kiểm chứng: TC-UNIT-PRESET-010, TC-UNIT-PRESET-011
- **AC-L02-06** (REQ-L02-10, 11, 12, 13)
  - Given tệp có Sharpness 40, GrainSize 25, GrainFrequency 50, PostCropVignetteAmount −20, ConvertToGrayscale True, LensProfileEnable 1, `CameraProfile`, `Look` có `Table_*`, `RedHue`, `MaskGroupBasedCorrections`, `crs:FutureField2030`, `Clarity2012 = 250`, When nhập, Then `sharpen.amount = 40`, grain/vignette map đúng, `saturation = −100`, `lens.enable` thuộc nhóm `optics`; `unsupported` liệt kê CameraProfile, Look (kèm tên look), RedHue, mask; `unknown` có FutureField2030 và `extra.xmp_unknown` giữ nguyên; `Clarity2012` kẹp 100 + `clamped`; không có lỗi.
  - Kiểm chứng: TC-UNIT-PRESET-012, TC-UNIT-XMP-005
- **AC-L02-07** (REQ-L02-14, 15, 16)
  - Given bộ XMP-SET (≥ 30 tệp tự tạo), When nhập, Then `coverage` trung bình ≥ 90 %, min ≥ 75 %, mỗi báo cáo có đủ các nhóm; Given tệp PV2010 chỉ có `Exposure`, `FillLight`, Then không map, `accuracy = low`, `unsupported{legacy_process}`.
  - Kiểm chứng: TC-INT-XMP-001, TC-UNIT-XMP-006
- **AC-L02-08** (REQ-L02-17)
  - Given bộ tham chiếu được Legal duyệt (≥ 10 ảnh × ≥ 10 preset không unsupported), When render LiteRAW Amount 100 và so với bản xuất tham chiếu (sRGB 16-bit, cùng crop), Then ΔE00 trung bình ≤ 3 (trung bình các cặp), báo cáo theo nhóm slider được lưu làm artifact; Given chưa có bộ được duyệt, Then test đánh dấu `skipped(license)` và verification ghi BLK-005.
  - Kiểm chứng: TC-GOLD-XMP-001
- **AC-L02-09** (REQ-L02-18)
  - Given repo, When chạy kiểm tra clean-room (rà dependency, chuỗi bảng `transform` có cột nguồn, không binary Adobe trong `resources/`), Then mọi mục bảng có nguồn thuộc danh sách §2 của `contracts/clean-room-sources.md`; review Legal ký trong verification.
  - Kiểm chứng: TC-UNIT-XMP-007
- **AC-L02-10** (REQ-L02-19, 20, 21, 24)
  - Given thư mục 100 `.xmp` (3 hỏng, 2 `.lrtemplate`, 1 sidecar không cài đặt), When nhập thư mục, Then 94 preset trong thư mục theo `crs:Group`, tên từ `crs:Name` (vi có dấu đúng), job có tiến độ và hủy được, báo cáo tổng 94/6 với lý do riêng từng loại bằng vi và en; nhập lại cùng tệp ⇒ hỏi Thay thế/Giữ cả hai.
  - Kiểm chứng: TC-E2E-XMP-001, TC-INT-XMP-002
- **AC-L02-11** (REQ-L02-22)
  - Given cờ `xmp-export` bật và preset có tone/HSL/curve/grading, When xuất rồi nhập lại, Then mọi path `invertible` sai khác ≤ 1e-3; path không khả nghịch (look LUT, retouch) liệt kê trong báo cáo xuất; tệp mở được trong Lightroom Classic (kiểm thủ công, ghi bằng chứng).
  - Kiểm chứng: TC-UNIT-PRESET-015, TC-E2E-XMP-002
- **AC-L02-12** (REQ-L02-23)
  - Given tệp 64 KiB và lô 100 tệp trên máy Tier B, When đo, Then một tệp ≤ 20 ms p95, lô ≤ 3 s, UI frame time không vượt NFR-004 trong lúc nhập.
  - Kiểm chứng: TC-PERF-XMP-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Parse + map 1 tệp ≤ 64 KiB | ≤ 20 ms p95 (Tier B) | criterion `xmp_import` |
| Lô 100 tệp | ≤ 3 s, UI không chặn | e2e perf |
| Coverage XMP-SET | trung bình ≥ 90 %, min ≥ 75 % | TC-INT-XMP-001 |
| Độ giống so với LR (bộ được phép) | ΔE00 mean ≤ 3 (NFR-036) | TC-GOLD-XMP-001 |
| Fuzz `xmp_parse` | 1 h không crash/OOM; RSS ≤ 64 MB | cargo-fuzz nightly |
| Round-trip xuất/nhập | ≤ 1e-3 | TC-UNIT-PRESET-015 |

## 6. UX, i18n, tooltip, hướng dẫn
- Lối vào: thư viện preset → "Nhập…" (`preset.import.xmp` đã có) nhận `.xmp`, nhiều tệp, thư mục; kéo-thả tệp vào thư viện.
- Hộp thoại báo cáo `ImportReportDialog`: tóm tắt 1 dòng, 4 tab (Đã nhập / Xấp xỉ / Không hỗ trợ / Khác), mỗi dòng: tên dễ hiểu + `crs` gốc (font mono) + giá trị; nút "Sao chép báo cáo" (văn bản thuần, không đường dẫn).
- Thẻ preset nhập có nhãn chữ "Nhập từ .xmp" + biểu tượng thông tin khi `accuracy = low` hoặc có `unsupported` (tooltip giải thích: "Một số thông số Lightroom chưa có tương đương; kết quả có thể khác").
- Key mới (vi trước, en cùng PR): `preset.import.report.{title,summary,mapped,approximated,unsupported,unknown,clamped,copy}`, `preset.import.field.{basic,wb,curve,hsl,grading,detail,effects,lens,profile,calibration,mask,geometry,other}`, `preset.import.note.{approx_tone,approx_hsl_center,grayscale_desat,legacy_process,profile_table,look_table,mask_later}`, `preset.import.error.{lrtemplate,dcp,no_settings,too_large,unsafe_xml}`, `preset.import.badge.xmp`, `preset.export.xmp` (v1). Tooltip 4 trường cho nút Nhập và badge (DEC-010).
- Guide: `09-preset-va-ngu-canh#nhap-xmp` — giải thích "xấp xỉ" là gì, vì sao profile/Look không nhập được, cách nhập thư mục.

## 7. Dữ liệu & hợp đồng
- `contracts/xmp-map.md` — bảng ánh xạ cho người (exact/approx/unsupported, transform, ghi chú, nguồn), `COMMON_SET`.
- `contracts/xmp_map.sample.toml` — mẫu định dạng `xmp_map.toml` v1 (một phần).
- `contracts/xmp_types.rs` — `XmpDoc`, `MapEntry`, `MapKind`, `Transform`, `ImportReport`, `ReportField`, `Accuracy`, giới hạn.
- `contracts/clean-room-sources.md` — danh sách nguồn được phép/cấm, quy trình REA-01/REA-02, nhật ký nguồn cho từng transform.
- IPC (bổ sung `ipc-preset.md` của L01, cùng tauri-specta): `preset_import_file` mở rộng nhận `.xmp` → `{preset_id, report: ImportReport}`; `preset_import_xmp_batch(paths) → JobId`; `preset_export_xmp(preset_id, path)` (cờ). Lỗi: `E_PRESET_INVALID` (DEC-011).

## 8. Rủi ro & phụ thuộc
- RISK-006 (khác biệt so với LR) — giảm bằng phân loại approx minh bạch, golden theo nhóm, hiệu chỉnh `transform` bằng REA-02.
- BLK-005 (license bộ tham chiếu/Lightroom) — golden NFR-036 có điều kiện; không chặn phát hành import (coverage là tiêu chí MVP).
- Phụ thuộc: L01 (PresetFile, nhóm, WB tương đối), P02 schema, P06 chuẩn hóa curve, L03 (`effects.vignette.style` đề xuất), F04 (job/IPC).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — Số phiên bản `crs:ProcessVersion` cho PV2012 (06_DATA_MODEL §4 ghi "≥ 11.0" — có vẻ sai; tệp tự tạo cho thấy dạng "6.7", "10.0", "11.0", "15.4"…). Đề xuất: không dựa vào số; nhận diện theo sự có mặt của trường hậu tố `2012`; xác minh bằng REA-01 — Tech Lead — trước Review
- [ ] Q2 — 06_DATA_MODEL §4 ghi Sharpness "scale 100/150"; P02 `sharpen.amount` 0–150 cùng thang với LR ⇒ đề xuất 1:1 (DEC đề xuất L-13); cập nhật 06 qua CHG — Imaging Lead — trước Review
- [ ] Q3 — TC-UNIT-PRESET-012 liệt kê `GrainSize` là không hỗ trợ, mâu thuẫn với P02 có `effects.grain.size` ⇒ đề xuất sửa TC dùng `LensManualDistortionAmount`/`CameraProfile` làm ví dụ — QA — trước Review
- [ ] Q4 — Thang Tint của LR so với `wb.tint` (Duv = −tint/3000, Q-P05-05): 1:1 là xấp xỉ; bảng chuyển `tint_table` (xmp-map §3) ban đầu đồng nhất, cần đo REA-02 trên ColorChecker để hiệu chỉnh (Q-P05-05) — Imaging Lead — S7
- [ ] Q5 — Nhập mask cục bộ (gradient/radial) khi SPEC-M01 sẵn sàng: spec riêng hay CHG L02 — PM — S8
- [ ] Q6 — Legal: dùng bản xuất Lightroom do nhóm tự render (bản quyền hợp lệ) làm golden có vi phạm EULA không; nếu không được, NFR-036 chỉ đo bằng đánh giá thị giác — Legal — trước Review (BLK-005)
- [ ] Q7 — IMP-IO-009 ghi "ΔE vs LR export ≤ 6" trong khi NFR-036 ghi ≤ 3: chọn ≤ 3 theo NFR (nguồn yêu cầu), ≤ 6 là mức cảnh báo nội bộ? — PO — trước Review
- [ ] Q8 — 06_DATA_MODEL §4 map `ConvertToGrayscale → look.bw` nhưng P02 không có `look.bw`; spec này dùng `saturation = −100` (approx). Có cần CHG P02 thêm trộn kênh B&W (`GrayMixer*`) không — Imaging Lead — S8
- [ ] Q9 — `PostCropVignetteStyle` phụ thuộc `effects.vignette.style` (DEC đề xuất L-11 của SPEC-L03); nếu không duyệt, ghi approx — Tech Lead — cùng L03
