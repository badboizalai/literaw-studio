# 03 — Color Science

> **DEC-004 (2026-12-16):** BiSeNet/CelebAMask-HQ không được phân phối (dataset phi thương mại). Bản 1.0 dùng MediaPipe Selfie Multiclass (da/tóc) + polygon từ Face Landmarker (mắt/mày/môi/miệng) + guided filter. Mọi nhắc tới class BiSeNet bên dưới hiểu là class tương ứng của Track A. Xem `14-spec-driven/06_CONSISTENCY_DECISIONS.md`.


- **Mục đích:** Quy định quản lý màu, camera profile, film simulation, skin-aware LUT, tone mapping và phương pháp kiểm thử ΔE2000.
- **Phạm vi:** `literaw-color`, node N05–N13, N18 của pipeline.
- **Chủ sở hữu:** Imaging/Color Scientist
- **Trạng thái:** Draft
- **Liên kết:** [02_IMAGE_PIPELINE](02_IMAGE_PIPELINE.md), [06_DATA_MODEL_FORMATS](06_DATA_MODEL_FORMATS.md), research `06-research/05_TREND_COLOR.md`

## 1. Quản lý màu (Color management)
```mermaid
flowchart LR
  CAM["Camera RGB (linear, sau WB)"] -->|"ColorMatrix1/2 nội suy theo CCT\n+ ForwardMatrix (nếu có)"| XYZ["CIE XYZ D50"]
  XYZ -->|"Bradford D50→D65 + M_Rec2020"| WORK["Working: linear Rec.2020 (D65) — DEC-019"]
  WORK --> GRADE["Các node grade/look (N07–N16)"]
  GRADE -->|"M_target + gamut mapping"| OUT["Output: sRGB / Display P3 / AdobeRGB / Rec2020"]
  WORK -->|"Display transform + ICC màn hình"| SCREEN["Màn hình (Windows ICM profile qua WCS/ICC)"]
```
| Quyết định | Giá trị | Lý do |
|---|---|---|
| Working space | **Linear Rec.2020 D65, RGBA16F lưu / f32 tính** (DEC-019, REQ-P04-01) — **cố định, không cấu hình ở 1.0** (không có `work_space` trong `settings.json` v2 — CHG-009, DEC-153) | Primary thực (không ảo như ProPhoto) → ít số âm ở vùng bão hòa; an toàn cho HDR về sau |
| Phương án bị loại | Linear ProPhoto RGB D50 | Primary ảo (blue ngoài quang phổ) → số âm ở vùng bão hòa; gần LR (Melissa RGB) nhưng không cần cho import .xmp (DEC-019) |
| Adaptation | Bradford (D65↔D50) | Chuẩn ICC |
| Monitor | Đọc ICC màn hình qua Windows (`GetICMProfile`/WCS), chuyển display transform ở shader hiển thị; fallback sRGB | Quan trọng cho chỉnh da |
| Soft-proof (v1) | Áp ICC output + mô phỏng intent | |
| Quantization | Dither blue-noise ±0.5 LSB khi xuống 8-bit | tránh banding bầu trời |
| Hiển thị trong webview | Canvas với `colorSpace` đúng; nếu WebView2 màn hình wide-gamut → P3 | xem 01 §6.2 |

### 1.1 Gamut mapping
Giá trị ngoài gamut đích: chuyển sang **Oklab/Okhsl**, giảm chroma giữ hue/lightness (binary search C trên đường L const, 8 vòng) + "soft knee" 90–100% biên gamut để tránh banding. Tránh clip từng kênh RGB (gây lệch hue da).

## 2. Camera profile
### 2.1 Nguồn dữ liệu (theo ưu tiên)
1. **DCP** (Adobe DNG Camera Profile) nếu người dùng chỉ định hoặc có sẵn: `ColorMatrix1/2`, `ForwardMatrix1/2`, `HueSatMap`, `LookTable`, `ToneCurve`, `ProfileCalibrationSignature`. LiteRAW tự cài parser TIFF-like (không dùng DNG SDK).
2. **Ma trận trong DNG / LibRaw (`rgb_cam`, `cam_xyz`)** cho RAW khác. Dựa bảng của dcraw/LibRaw `adobe_coeff`.
3. **Profile nội bộ "VN Neutral"** (dự án tự xây): chạy trên chart (ColorChecker/SG) chụp bằng các body phổ biến (Sony A7 III/IV, Canon R6, Nikon Z6, Fuji X-T5/X-T30) → tối ưu ma trận 3×3 + LUT hue-sat 36×8×3 nhẹ nhằm cho **tông da châu Á** trung tính, ít ngả vàng/xanh lá. Dữ liệu chart + script tạo profile commit trong `tools/profile-gen/`; dùng dữ liệu thu thập bởi chính dự án, **không** bóc từ Adobe/Camera Raw.
### 2.2 Công thức
Cho illuminant CCT `T` (từ WB): `M(T) = α·M1 + (1−α)·M2`, `α = (1/T − 1/T2)/(1/T1 − 1/T2)` (nội suy theo mired). ForwardMatrix ưu tiên: `CAM→XYZ_D50 = FM(T)·diag(1/(cam_neutral))`. HueSatMap áp trong không gian HSV của **ProPhoto linear** (trục V dùng sRGB OETF nếu tag `ProfileHueSatMapEncoding = 1` theo DNG Spec, REQ-P04-09) như quy định DNG spec (chỉ nội bộ bước áp DCP; không gian làm việc vẫn là Rec.2020 — DEC-019) (§ "Hue/Sat map").
### 2.3 Danh sách profile phát hành
| ID | Mục đích | Nguồn |
|---|---|---|
| `camera_matrix` | Ma trận hiệu chuẩn DNG trực tiếp (mặc định không LUT) | ma trận camera không LUT (DRT v1 xử lý đường cong ở N18; Q-P04-03) |
| `vn_neutral` | Mặc định chân dung, da châu Á | tự dựng |
| `vn_portrait_soft` | Tương phản thấp, highlight roll-off mềm | tự dựng |
| `flat_log` | Cho grade LUT ngoài | linear→log |
| `vendor_*` (v1) | Mô phỏng Provia/Velvia/Astia/Classic Chrome… | chỉ **tham chiếu thẩm mỹ**, đặt tên trung tính, không sao chép LUT hãng |

## 3. Film simulation
Ghi chú pháp lý: không copy LUT/film recipe độc quyền của Fujifilm/Kodak; tạo "look lấy cảm hứng" bằng tham số tự định nghĩa và dữ liệu đo/đối chiếu riêng. Tên preset dùng tên mô tả (vd. "Classic Neg-VN", "Cream Film") tránh nhãn hiệu.

```mermaid
flowchart LR
  A["Scene-linear"] --> B["Film tone curve\n(toe, shoulder, per-channel gamma\nmô phỏng density curve)"]
  B --> C["Cross-channel matrix 3×3\n(dye coupling, 'tông nhựa phim')"]
  C --> D["3D LUT 33³ (hue/sat style)"]
  D --> E["Halation\n(bright-pass -> blur đỏ-cam, N16)"]
  E --> F["Grain\n(density-dependent, N16)"]
  F --> G["Output"]
```
| Thành phần | Mô hình | Tham số chính |
|---|---|---|
| Density curve | `D = Dmin + (Dmax−Dmin)·sigmoid(γ·(log2 E − E0))` per channel; chuyển lại `T = 10^(−D)` | `gamma_r/g/b`, `toe`, `shoulder`, `lift` |
| Dye coupling | ma trận 3×3 (hàng cộng = 1) | `mix[9]` |
| LUT | tetrahedral interpolation 33³ trong không gian log-encoded (ACEScct-like) để nội suy mượt vùng tối | `lut_id`, `amount 0–200` (200% = extrapolate `lut + (lut−id)·(a−1)` có clamp mềm) |
| Halation | threshold 0.8·white, blur Kawase 3 tầng, tint `(1.0, 0.35, 0.15)`, amount 0–100 | `radius`, `threshold`, `tint` |
| Grain | 2 lớp: hạt mịn + hạt thô; biên độ ∝ `sqrt(density·(1−density))` (Poisson-like), kích thước ∝ độ phân giải xuất (đổi cách xem 100% vs fit không đổi cảm giác) | `amount`, `size`, `roughness`, `color_grain 0–1` |
Preset phim "kiểu Á": **Fuji-like cool-teal shadow, lift đen, lì (Morandi), cream film VN** – tham số cụ thể ở `docs/06-research/presets_vn.json`.

## 4. LUT `.cube` & skin-aware
- Parser `.cube` 1D (`LUT_1D_SIZE` 2..65 536) / 3D (`LUT_3D_SIZE` 2..129), `DOMAIN_MIN/MAX`, `LUT_1D/3D_INPUT_RANGE`, giới hạn tệp ≤ 64 MiB, dòng ≤ 1 024 byte (SPEC-P08). Theo `DEC-060` (`CHG-0017`, `CHG-0069`): lưu LUT 3D kích thước gốc tới 65³ dạng `f32` (GPU `rgba32float`, lưu chuẩn hóa `.lutbin` trong thư viện, bỏ cache `.lut33`); chỉ resample tetrahedral về 65³ khi `65 < N ≤ 129`; nội suy 3D tetrahedral, 1D tuyến tính từng kênh.
- **Cảnh báo không gian:** LUT `.cube` thường kỳ vọng không gian hiển thị (sRGB / Rec.709) hoặc log. Bản ghi thư viện khai báo `input_space ∈ {display_srgb, display_rec709_g24, scene_log_literaw}` (mặc định `display_srgb`; các không gian log hãng như S-Log3/F-Log hoãn sang v1.x theo `Q-P08-03`); app chuyển Working→`input_space`→LUT→Working.
### 4.1 Skin-aware (bảo vệ tông da)
Mục tiêu: Look màu mạnh (teal-orange, xanh phim) **không làm da ngả xanh/xám/cam gắt**.
1. Ước lượng trọng số da `w_skin ∈ [0,1]` mỗi pixel, hai tầng:
   - **Hue-band (mọi ảnh, rẻ):** **band da MVP cho N10/N11** (`SkinBand` v1, SPEC-P05 plan §6, `Q-P05-09`): trong **Oklab/OkLCh**, hue h tâm 58° nửa rộng 22° mềm 10° (lõi 44–72°, bằng 0 ngoài 24–92°), `C` smoothstep `[0,015..0,03]` đến `[0,16..0,22]`, `L` smoothstep `[0,25..0,35]` đến `[1,1..1,3]` (hiệu chỉnh trên 60 ảnh ở `IMP-COL-008`). Ghi rõ: bảo vệ LUT tại N13 (SPEC-P08) dùng `protect_weight` Lab `h_ab` 20–75° đỉnh 48° (`DEC-037`), không cùng định nghĩa với band này. Có thể bổ sung "skin locus" thống kê trong không gian Cb/Cr.
   - **Face-parsing (khi có, chính xác):** class `skin` (+ neck) từ Track A (MediaPipe, DEC-004) nhân với hue-band để loại tường gỗ/áo cam: `w = w_hue · mask_ai`.
2. Áp dụng: `out = lerp(lut(c), c_graded_neutral, protect · w_skin)` trong đó `c_graded_neutral` = c sau tone/exposure nhưng **chưa** qua hue shift của LUT; thêm tuỳ chọn `skin_hue_clamp`: giới hạn dịch hue da ≤ ±6°, chroma da ∈ [0.8,1.15]× gốc, lightness ≤ ±5%.
3. UI: slider "Bảo vệ tông da" 0–100 (mặc định 60 cho preset VN; 0 cho creative).
4. Test: bộ da (≥ 60 ảnh chân dung, Fitzpatrick II–V, hầu hết da Á) — metric: hue da lệch ≤ 8° và ΔE00 giữa da trước/sau ≤ ngưỡng của preset (khai báo `skin_delta_max`).

## 5. Tone mapping & scene→display
- **Scene-referred:** các node exposure/WB/HSL/grade làm việc trên linear; DRT (display rendering transform) **chỉ áp ở N18** (output transform); N09 chỉ encode/decode quanh LUT curve, không tone-map (Q-P05-03):
  **DRT v1** (`REQ-P05-18`, `Q-P05-03`): `F(x) = M_in⁻¹ · T(M_in · x)` với inset luminance `s = 0,12`, log-logistic Naka–Rushton `T(x) = x^c/(x^c + k^c)`, `c = 1,4`, `T(0,1845) = 0,1845`, khả nghịch giải tích trên `[0, 1 − 2⁻¹⁰]³`, không tham số người dùng (c/s đóng băng trước Beta — `Q-P05-13`).
- **Highlight roll-off mềm** (shoulder) để da sáng không cháy cứng: shoulder bắt đầu 0.80 display.
- **Chế độ "Basic" của LR (Highlights/Shadows…)** map sang N08 qua bảng chuyển đổi hệ số (06_DATA_MODEL §xmp).
- Tone mapping **local** cho "Shadows/Highlights": Local N08 dùng guided filter (`auto`) hoặc Fast LLF (`K = 8, σ_r = 1 EV`), hai biến thể thống nhất giao diện.
- Tránh halo: giới hạn biên độ edge-aware `α=0.8`, kiểm thử ảnh có biên sáng/tối (bầu trời–mái nhà); chỉ tiêu halo = overshoot MT-1 `L*` `≤ ΔL* 3` trong dải 2–64 px quanh biên trên SYN-EDGE (`REQ-P05-15`, `Q-P05-15`).

## 6. Kiểm thử màu & ΔE2000
| Test | Phương pháp | Ngưỡng |
|---|---|---|
| Ma trận camera | Chụp ColorChecker 24 patch (D65/A) → pipeline → so Lab tham chiếu | mean ΔE00 ≤ 4.0, max ≤ 9 (profile `vn_neutral` ≤ 3.0) |
| Round-trip working↔sRGB | gradient 16-bit | ≤ 1 LSB |
| LUT identity | LUT identity 33³ qua pipeline | max ΔE00 ≤ 0.2 |
| Tetrahedral vs reference (OCIO/py) | 10⁵ mẫu ngẫu nhiên | max ΔE00 ≤ 0.1 |
| Skin protect | 60 ảnh da, preset teal-orange mạnh | Δhue da ≤ 8°, ΔE00 da ≤ `skin_delta_max` |
| Cross-vendor GPU | NVIDIA/AMD/Intel/WARP | mean ΔE00 ≤ 0.3 giữa vendors |
| Preset import .xmp | 30 preset LR + ảnh → so với LR export (nếu có tham chiếu từ người dùng) | mean ΔE00 ≤ 6 (mục tiêu "tương tự", không bit-exact) |
| Display | calibrated panel (i1Display) kiểm tra ΔE00 hiển thị vs ICC | ≤ 2 |
Công thức: **CIEDE2000** (Sharma 2005 implementation, kiểm tra bằng bộ test 34 cặp chuẩn). Thư viện test `palette`/tự cài `literaw-color::deltae`.

## 7. Bảo toàn chi tiết màu trong retouch
Mọi thao tác retouch da (05) chạy trên **L trong Lab** hoặc **kênh Y của Oklab**, giữ nguyên `a,b` trừ khi chức năng "đều màu da"; cấm tách kênh RGB độc lập để tránh lệch tông.
