# Bảng ánh xạ `crs:*` → tham số LiteRAW — SPEC-L02

Status: Draft · Bản máy: `resources/xmp/xmp_map.toml` (v1, mẫu `xmp_map.sample.toml`). Bảng này là **bản đọc cho người**; CI so khớp hai bản (T-L02-02). Namespace `crs` = `http://ns.adobe.com/camera-raw-settings/1.0/`. Cột **Nguồn**: S1 = đặc tả XMP công khai, S3 = trang trợ giúp công khai (khoảng slider), R1 = tệp tự tạo (REA-01), R2 = đo hộp đen (REA-02) — `clean-room-sources.md`.

Ký hiệu loại: **E** exact (cùng nghĩa vật lý/đơn vị, chỉ kẹp) · **A** approx (cùng ý định, thuật toán khác; 1:1 trừ khi ghi) · **U** unsupported (bỏ + báo cáo) · **M** metadata.

## 1. Metadata
| crs | Loại | Đích / xử lý | Nguồn |
|---|---|---|---|
| `Name` (`rdf:Alt`) | M | tên preset (x-default → ngôn ngữ UI → tên tệp) | S1, R1 |
| `Group` (`rdf:Alt`) | M | thư mục thư viện | R1 |
| `Copyright`, `ContactInfo` | M | `provenance.copyright` (rút gọn ≤ 200 ký tự) | R1 |
| `UUID` | M | `extra.xmp_uuid` (không dùng làm id) | R1 |
| `Version`, `ProcessVersion` | M | `report.process_version`; nhận diện PV2012 theo trường hậu tố 2012 (Q1) | R1 |
| `PresetType`, `Cluster`, `SupportsAmount`, `SupportsColor`, `SupportsMonochrome`, `SupportsHighDynamicRange`, `SupportsNormalDynamicRange`, `SupportsSceneReferred`, `SupportsOutputReferred`, `CameraModelRestriction`, `HasSettings`, `ShortName`, `SortName`, `Description` | M | bỏ qua (không vào báo cáo unsupported); `Description` → `description` văn bản | R1 |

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
| `ConvertToGrayscale` = True | A | `saturation` | const −100 (ghi chú `grayscale_desat`) | R1 |
| `Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity` (họ cũ) | U | — | `legacy_process` | R1 |

## 3. White balance (nhóm `wb`, opt-in)
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `WhiteBalance` = As Shot | M | không overlay | — | R1 |
| `WhiteBalance` = Auto | A | `wb.mode` | const `auto` | R1 |
| `WhiteBalance` = Custom/Daylight/… + `Temperature` | E | `wb.mode`=`custom`, `wb.temp_k` | id, kẹp [2000, 50000] | S3, R1 |
| `Tint` | A | `wb.tint` | `tint_table` (bảng bên dưới), kẹp ±150 (Q4, Q-P05-05) | S3, R2 |
| `IncrementalTemperature` | A | `wb.relative.temp_mired_delta` | −3·v [ƯỚC LƯỢNG] | R2 |
| `IncrementalTint` | A | `wb.relative.tint_delta` | id | R2 |

Bảng chuyển `Tint` LR → `wb.tint` (`tint_table`, nội suy tuyến tính từng đoạn, đối xứng qua 0, Q-P05-05: LiteRAW Duv = −tint/3000): điểm neo `lr → liteRAW` = (0→0), (±50→±50), (±100→±100), (±150→±150). **Giá trị ban đầu = đồng nhất [ƯỚC LƯỢNG]**; hiệu chỉnh bằng đo REA-02 trên ColorChecker trong verification (chỉ sửa dữ liệu bảng trong `xmp_map.toml`, không sửa mã).

## 4. Curve, HSL, grading
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `ToneCurvePV2012` (Seq "x, y") | E | `curve.rgb` | `points255` (÷255, sắp, gộp x trùng, identity → bỏ) | S1, R1 |
| `ToneCurvePV2012Red/Green/Blue` | E | `curve.r/g/b` | `points255` | R1 |
| `ToneCurveName2012` ≠ Linear, không điểm | U | — | `named_curve` | R1 |
| `ToneCurve`, `ToneCurveName` (họ cũ) | U | — | `legacy_process` | R1 |
| `ParametricShadows/Darks/Lights/Highlights` | A | `curve.parametric.shadows/darks/lights/highlights` | id | S3 |
| `ParametricShadowSplit/MidtoneSplit/HighlightSplit` | A | `curve.parametric.splits[0..2]` | ÷100 | S3 |
| `HueAdjustment{Band}` | A | `hsl.{band}.h` | id | S3 |
| `SaturationAdjustment{Band}` | A | `hsl.{band}.s` | id | S3 |
| `LuminanceAdjustment{Band}` | A | `hsl.{band}.l` | id | S3 |
| (Band ∈ Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta → red…magenta; tâm dải P07 khác — ghi chú `approx_hsl_center`) | | | | |
| `ColorGrade{Shadow,Midtone,Highlight,Global}Hue` | A | `grading.{shadows,mids,highlights,global}.h` | id (độ) | S3 |
| `ColorGrade{…}Sat` | A | `…s` | id | S3 |
| `ColorGrade{Shadow,Midtone,Highlight,Global}Lum` | A | `…l` | id | S3 |
| `ColorGradeBlending` | A | `grading.blending` | id | S3 |
| `SplitToningShadowHue/Saturation` | A | `grading.shadows.h/s` | id (thua `ColorGrade*` nếu có) | S3 |
| `SplitToningHighlightHue/Saturation` | A | `grading.highlights.h/s` | id | S3 |
| `SplitToningBalance` | A | `grading.balance` | id | S3 |

## 5. Detail, effects, lens
| crs | Loại | Đích | Transform | Nguồn |
|---|---|---|---|---|
| `Sharpness` | A | `sharpen.amount` | id (0–150) | S3 |
| `SharpenRadius` | A | `sharpen.radius` | id (0,5–3,0) | S3 |
| `SharpenDetail` | A | `sharpen.detail` | id | S3 |
| `SharpenEdgeMasking` | A | `sharpen.mask` | id | S3 |
| `LuminanceSmoothing` | A | `denoise.luma` | id | S3 |
| `LuminanceNoiseReductionDetail` | A | `denoise.luma_detail` | id | S3 |
| `ColorNoiseReduction` | A | `denoise.chroma` | id | S3 |
| `LuminanceNoiseReductionContrast`, `ColorNoiseReductionDetail`, `ColorNoiseReductionSmoothness` | U | — | — | — |
| `PostCropVignetteAmount/Midpoint/Feather/Roundness` | A | `effects.vignette.amount/midpoint/feather/roundness` | id | S3 |
| `PostCropVignetteStyle` (1/2/3) | A | `effects.vignette.style` (đề xuất L03) | 1→`exposure`+highlights, 2→`exposure`, 3→`paint` | R1 |
| `PostCropVignetteHighlightContrast` | A | `effects.vignette.highlights` (đề xuất L03) | id | S3 |
| `GrainAmount` | A | `effects.grain.amount` | id | S3 |
| `GrainSize` | A | `effects.grain.size` | id | S3 |
| `GrainFrequency` | A | `effects.grain.roughness` | 100 − v [ƯỚC LƯỢNG] | R2 |
| `LensProfileEnable` | A | `lens.enable` (nhóm `optics`) | bool | R1 |
| `LensProfileDistortionScale` | A | `lens.distortion` | id (0–200) | S3 |
| `LensProfileVignettingScale` | A | `lens.vignette` | id (0–200) | S3 |
| `LensProfileName`, `LensProfileFilename`, `LensProfileDigest`, `LensProfileSetup` | U | — | profile của bên thứ ba | — |
| `LensManualDistortionAmount`, `VignetteAmount`, `VignetteMidpoint`, `Defringe*`, `AutoLateralCA`, `PerspectiveVertical/Horizontal/Rotate/Scale/Aspect/X/Y`, `Upright*` | U | — | geometry/lens thủ công không thuộc preset | — |

## 6. Không hỗ trợ có chủ đích (DEC đề xuất L-12)
| crs | Lý do (key `preset.import.note.*`) |
|---|---|
| `CameraProfile`, `CameraProfileDigest`, `ProfileName` | `profile_table` — profile máy ảnh là dữ liệu riêng |
| `Look` (struct: Name, Amount, Table, Parameters), `LookTable`, `RGBTable`, `RGBTableAmount`, `Table_*` | `look_table` — bảng nhị phân không công bố; chỉ báo tên look |
| `ShadowTint`, `RedHue`, `RedSaturation`, `GreenHue`, `GreenSaturation`, `BlueHue`, `BlueSaturation` | calibration chưa có tương đương (P04) |
| `GrayMixer{Band}` | trộn kênh B&W chưa có (Q8) |
| `MaskGroupBasedCorrections`, `GradientBasedCorrections`, `CircularGradientBasedCorrections`, `PaintBasedCorrections` | `mask_later` |
| `RetouchInfo`, `RedEyeInfo`, `RetouchAreas` | xóa vết/mắt đỏ theo ảnh, không thuộc preset |
| `CropTop/Left/Bottom/Right/Angle`, `HasCrop`, `CropConstrainToWarp` | crop thuộc lớp `never` (L01) |

## 7. COMMON_SET (mẫu số coverage, 68 trường)
`Exposure2012, Contrast2012, Highlights2012, Shadows2012, Whites2012, Blacks2012, Texture, Clarity2012, Dehaze, Vibrance, Saturation, WhiteBalance, Temperature, Tint, ToneCurvePV2012, ToneCurvePV2012Red, ToneCurvePV2012Green, ToneCurvePV2012Blue, ParametricShadows, ParametricDarks, ParametricLights, ParametricHighlights`, 24 trường HSL, `ColorGradeShadowHue, ColorGradeShadowSat, ColorGradeShadowLum, ColorGradeMidtoneHue, ColorGradeMidtoneSat, ColorGradeMidtoneLum, ColorGradeHighlightHue, ColorGradeHighlightSat, ColorGradeHighlightLum, ColorGradeBlending, SplitToningBalance, Sharpness, LuminanceSmoothing, ColorNoiseReduction, PostCropVignetteAmount, PostCropVignetteMidpoint, PostCropVignetteFeather, GrainAmount, GrainSize, GrainFrequency, ConvertToGrayscale, CameraProfile`.
Ghi chú: `CameraProfile` cố ý nằm trong COMMON_SET (không map được) để coverage phản ánh trung thực; một preset chỉ đổi profile có coverage thấp.
