# Bảng ánh xạ `crs:*` → tham số LiteRAW — SPEC-L02

Status: Approved (CHG-0107) · Bản máy: `resources/xmp/xmp_map.toml` (v1, mẫu `xmp_map.sample.toml`). Bảng này là **bản đọc cho người**; CI so khớp hai bản (T-L02-02). Namespace `crs` = `http://ns.adobe.com/camera-raw-settings/1.0/`. Cột **Nguồn**: S1 = đặc tả XMP công khai, S3 = trang trợ giúp công khai (khoảng slider), R1 = tệp tự tạo (REA-01), R2 = đo hộp đen (REA-02) — `clean-room-sources.md`.

Ký hiệu loại: **E** exact (cùng nghĩa vật lý/đơn vị, chỉ kẹp) · **A** approx (cùng ý định, thuật toán khác; 1:1 trừ khi ghi) · **U** unsupported (bỏ + báo cáo) · **M** metadata. Mọi key ghi chú có tiền tố `common.xmp_import.note.` (tuân thủ `locale.schema.json` SPEC-F05).

## 1. Metadata
| crs | Loại | Đích / xử lý | Nguồn |
|---|---|---|---|
| `Name` (`rdf:Alt`) | M | tên preset `PresetName::Text` (`vi` → `x-default` → mục đầu → tên tệp không đuôi, ≤ 80 ký tự; `en` nếu có) | S1, R1 |
| `Group` (`rdf:Alt`) | M | thư mục thư viện (chuẩn hóa tương thích `PresetLibrary::validate_folder`, ≤ 128 byte) | R1 |
| `Copyright`, `ContactInfo` | M | `extra.xmp_copyright` (rút gọn ≤ 200 ký tự; không ghi vào `Provenance` vì `deny_unknown_fields`) | R1 |
| `UUID` | M | `extra.xmp_uuid` (không dùng làm id) | R1 |
| `Version`, `ProcessVersion` | M | `report.process_version`; nhận diện họ PV cũ theo trường không hậu tố `2012` (CHG-0107 Q1) | R1 |
| `PresetType`, `Cluster`, `SupportsAmount`, `SupportsColor`, `SupportsMonochrome`, `SupportsHighDynamicRange`, `SupportsNormalDynamicRange`, `SupportsSceneReferred`, `SupportsOutputReferred`, `CameraModelRestriction`, `HasSettings`, `ShortName`, `SortName`, `Description` | M | bỏ qua (không vào báo cáo unsupported); `Description` → `description: PresetName::Text` (≤ 80 ký tự, bỏ nếu rỗng) | R1 |

## 2. Cơ bản & presence
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `Exposure2012` | E | `exposure.ev` | id, kẹp [−5, 5] | S3, R1 |
| `Contrast2012` | A | `tone.contrast` | id | S3, R2 |
| `Highlights2012` | A | `tone.highlights` | id | S3, R2 |
| `Shadows2012` | A | `tone.shadows` | id | S3, R2 |
| `Whites2012` | A | `tone.whites` | id | S3, R2 |
| `Blacks2012` | A | `tone.blacks` | id | S3, R2 |
| `Texture` | A | `presence.texture` | id | S3 |
| `Clarity2012` | A | `presence.clarity` | id | S3 |
| `Dehaze` | A | `presence.dehaze` | id | S3 |
| `Vibrance` | A | `vibrance` | id | S3 |
| `Saturation` | A | `saturation` | id | S3 |
| `ConvertToGrayscale` = True | A | `saturation` | const −100 (ghi chú `common.xmp_import.note.grayscale_desat`) | R1 |
| `Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity` (họ cũ) | U | — | `common.xmp_import.note.legacy_process` | R1 |

## 3. White balance (nhóm `wb`, opt-in)
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `WhiteBalance` = As Shot | M | không overlay (được tính là đã xử lý, không giảm coverage) | — | R1 |
| `WhiteBalance` = Auto | A | `wb.mode` | const `auto` | R1 |
| `WhiteBalance` = Custom/Daylight/… + `Temperature` | E | `wb.mode`=`custom`, `wb.temp_k` | id, kẹp [2000, 50000] | S3, R1 |
| `WhiteBalance` = tên preset WB (Daylight/Cloudy/…) không kèm `Temperature`/`Tint` | U | — | không có bảng WB theo từng máy | R1 |
| `Tint` | A | `wb.tint` | `piecewise_linear` (`tint_table` bên dưới), kẹp ±150 (CHG-0107 Q4, Q-P05-05) | S3, R2 |
| `IncrementalTemperature` | A | `wb.relative.temp_mired_delta` | −3·v `[ƯỚC LƯỢNG]`, kẹp ±200 (chỉ khi không có WB tuyệt đối; `tint_delta` thiếu điền `0`) | R2 |
| `IncrementalTint` | A | `wb.relative.tint_delta` | id, kẹp ±150 (chỉ khi không có WB tuyệt đối; `temp_mired_delta` thiếu điền `0`) | R2 |

Bảng chuyển `Tint` LR → `wb.tint` (`tint_table`, nội suy tuyến tính từng đoạn `Transform::PiecewiseLinear`, đối xứng lẻ qua 0, Q-P05-05: LiteRAW Duv = −tint/3000): điểm neo không âm `lr → liteRAW` = `(0→0), (50→50), (100→100), (150→150)`. **Giá trị ban đầu = đồng nhất `[ƯỚC LƯỢNG]`**; hiệu chỉnh bằng đo REA-02 trên ColorChecker trong verification (chỉ sửa dữ liệu bảng trong `xmp_map.toml` và nhật ký `clean-room-sources.md` §4, không sửa mã).

## 4. Curve, HSL, grading
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `ToneCurvePV2012` (Seq "x, y") | E | `curve.rgb` | `points255` (SPEC-P06 §7: ÷255, làm tròn 1e-4, sắp x, trùng x giữ điểm sau, > 16 điểm lấy mẫu lại 16 điểm đều, identity → bỏ) | S1, R1 |
| `ToneCurvePV2012Red/Green/Blue` | E | `curve.r/g/b` | `points255` | R1 |
| `ToneCurveName2012` ≠ Linear, không điểm | U | — | `common.xmp_import.note.named_curve` | R1 |
| `ToneCurve`, `ToneCurveName` (họ cũ) | U | — | `common.xmp_import.note.legacy_process` | R1 |
| `ParametricShadows/Darks/Lights/Highlights` | A | `curve.parametric.shadows/darks/lights/highlights` | id | S3 |
| `ParametricShadowSplit/MidtoneSplit/HighlightSplit` | A | `curve.parametric.splits` (`[0..2]`) | ÷100 (phần tử thiếu điền từ mặc định P02 `[0.25, 0.5, 0.75]`, kẹp `prefixItems`, tăng nghiêm ngặt) | S3 |
| `HueAdjustment{Band}` | A | `hsl.{band}.h` | id | S3 |
| `SaturationAdjustment{Band}` | A | `hsl.{band}.s` | id | S3 |
| `LuminanceAdjustment{Band}` | A | `hsl.{band}.l` | id | S3 |
| (Band ∈ Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta → red…magenta; tâm dải P07 khác — ghi chú `common.xmp_import.note.approx_hsl_center`) | | | | |
| `ColorGrade{Shadow,Midtone,Highlight,Global}Hue` | A | `grading.{shadows,mids,highlights,global}.h` | id (độ, 0–360) | S3 |
| `ColorGrade{…}Sat` | A | `…s` | id (0–100) | S3 |
| `ColorGrade{Shadow,Midtone,Highlight,Global}Lum` | A | `…l` | id (−100..100) | S3 |
| `ColorGradeBlending` | A | `grading.blending` | id (0–100) | S3 |
| `SplitToningShadowHue/Saturation` | A | `grading.shadows.h/s` | id (thua `ColorGrade*` nếu cùng kênh có cả hai — DEC-094, ghi `info` `split_toning_overridden`) | S3 |
| `SplitToningHighlightHue/Saturation` | A | `grading.highlights.h/s` | id (thua `ColorGrade*` nếu cùng kênh có cả hai) | S3 |
| `SplitToningBalance` | A | `grading.balance` | id (−100..100) | S3 |

## 5. Detail, effects, lens
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `Sharpness` | A | `sharpen.amount` | id (0–150, CHG-0107 Q2) | S3 |
| `SharpenRadius` | A | `sharpen.radius` | id (0,5–3,0) | S3 |
| `SharpenDetail` | A | `sharpen.detail` | id (0–100) | S3 |
| `SharpenEdgeMasking` | A | `sharpen.mask` | id (0–100) | S3 |
| `LuminanceSmoothing` | A | `denoise.luma` | id (0–100) | S3 |
| `LuminanceNoiseReductionDetail` | A | `denoise.luma_detail` | id (0–100) | S3 |
| `ColorNoiseReduction` | A | `denoise.chroma` | id (0–100) | S3 |
| `LuminanceNoiseReductionContrast`, `ColorNoiseReductionDetail`, `ColorNoiseReductionSmoothness` | U | — | `common.xmp_import.note.nr_extra_unsupported` | — |
| `PostCropVignetteAmount/Midpoint/Feather/Roundness` | A | `effects.vignette.amount/midpoint/feather/roundness` | id | S3 |
| `PostCropVignetteHighlightContrast` | A | `effects.vignette.highlights` (đã có trong P02 qua CHG-0097) | id (0–100) | S3 |
| `PostCropVignetteStyle` (1/2/3) | A | — (không có `effects.vignette.style` ở v1 theo SPEC-L03/CHG-0096) | ghi `approximated` với `common.xmp_import.note.vignette_style_fixed` | R1 |
| `GrainAmount` | A | `effects.grain.amount` | id (0–100) | S3 |
| `GrainSize` | A | `effects.grain.size` | id (0–100) | S3 |
| `GrainFrequency` | A | `effects.grain.roughness` | `100 − v` `[ƯỚC LƯỢNG]` | R2 |
| `LensProfileEnable` | A | `lens.enable` (nhóm `optics`) | bool | R1 |
| `LensProfileDistortionScale` | A | `lens.distortion` | id (0–200) | S3 |
| `LensProfileVignettingScale` | A | `lens.vignette` | id (0–200) | S3 |
| `LensProfileName`, `LensProfileFilename`, `LensProfileDigest`, `LensProfileSetup` | U | — | `common.xmp_import.note.profile_table` — profile của bên thứ ba | — |
| `LensManualDistortionAmount`, `VignetteAmount`, `VignetteMidpoint`, `Defringe*`, `AutoLateralCA`, `PerspectiveVertical/Horizontal/Rotate/Scale/Aspect/X/Y`, `Upright*` | U | — | `common.xmp_import.note.manual_optics_unsupported` | — |

## 6. Không hỗ trợ có chủ đích (DEC-094, CHG-0107)
| crs | Lý do (key `common.xmp_import.note.*`) |
|---|---|
| `CameraProfile`, `CameraProfileDigest`, `ProfileName` | `profile_table` — profile máy ảnh là dữ liệu riêng |
| `Look` (struct: Name, Amount, Table, Parameters), `LookTable`, `RGBTable`, `RGBTableAmount`, `Table_*` | `look_table` — bảng nhị phân không công bố; chỉ báo tên look |
| `ShadowTint`, `RedHue`, `RedSaturation`, `GreenHue`, `GreenSaturation`, `BlueHue`, `BlueSaturation` | `calibration_unsupported` — calibration chưa có tương đương (P04) |
| `GrayMixer{Band}` | `grayscale_desat` — trộn kênh B&W hoãn sau v1 (Q8) |
| `MaskGroupBasedCorrections`, `GradientBasedCorrections`, `CircularGradientBasedCorrections`, `PaintBasedCorrections` | `mask_later` — mask cục bộ hoãn sau v1 (Q5) |
| `RetouchInfo`, `RedEyeInfo`, `RetouchAreas` | `retouch_image_specific` — xóa vết/mắt đỏ theo ảnh, không thuộc preset |
| `CropTop/Left/Bottom/Right/Angle`, `HasCrop`, `CropConstrainToWarp` | `crop_never` — crop thuộc lớp `never` (L01) |

## 7. COMMON_SET (mẫu số coverage, 68 trường)
`Exposure2012, Contrast2012, Highlights2012, Shadows2012, Whites2012, Blacks2012, Texture, Clarity2012, Dehaze, Vibrance, Saturation, WhiteBalance, Temperature, Tint, ToneCurvePV2012, ToneCurvePV2012Red, ToneCurvePV2012Green, ToneCurvePV2012Blue, ParametricShadows, ParametricDarks, ParametricLights, ParametricHighlights`, 24 trường HSL, `ColorGradeShadowHue, ColorGradeShadowSat, ColorGradeShadowLum, ColorGradeMidtoneHue, ColorGradeMidtoneSat, ColorGradeMidtoneLum, ColorGradeHighlightHue, ColorGradeHighlightSat, ColorGradeHighlightLum, ColorGradeBlending, SplitToningBalance, Sharpness, LuminanceSmoothing, ColorNoiseReduction, PostCropVignetteAmount, PostCropVignetteMidpoint, PostCropVignetteFeather, GrainAmount, GrainSize, GrainFrequency, ConvertToGrayscale, CameraProfile`.

Ghi chú:
- `CameraProfile` cố ý nằm trong `COMMON_SET` (không map được) để `coverage` phản ánh trung thực; một preset chỉ đổi profile có coverage thấp.
- Khi `WhiteBalance = "As Shot"` (lựa chọn giữ nguyên WB ảnh), trường này được xem là đã xử lý hợp lệ (không tính là thiếu trong mẫu số coverage).
