---
id: PLAN-P04
spec: SPEC-P04
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-P04 Color pipeline

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 4.1 Float tuyến tính, chuyển màu tường minh | Chuỗi camera → (WB, P05) → XYZ D50 → Bradford → Rec.2020 D65 → DRT → đích; mỗi ma trận có tên, test. |
| 4.2 Golden + CPU ref | N06/N18 có CPU ref f32; ma trận dựng f64; parity MT-1. |
| 4.3 Không clip ngầm; gamut mapping có chủ đích | Gamut compression N06 (§3.4) + gamut mapping Oklab N18 (§3.8) đặc tả; kẹp còn lại (y < 1 − 2⁻¹⁰ khi nghịch DRT; kênh âm sau compression d > L) được ghi rõ. |
| 4.4 Golden cần Imaging duyệt | ColorChecker/ICC golden do Imaging ký. |
| 8.1–8.2 License | moxcms (BSD-3/Apache), lcms2 (MIT) chỉ dev/test; không DCP/ICC bên thứ ba trong installer. |
| 9.1/9.3 Clean-room, thương hiệu | Công thức từ DNG Specification (công khai), Sharma 2005, Ottosson 2020; tên profile trung tính. |
| 12.2 Parser an toàn | Parser DCP có giới hạn + fuzz target `dcp_parse`. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-color/src/
  primaries.rs     # primaries + white → RGB↔XYZ (f64)
  cat.rs           # Bradford, xy↔XYZ
  cct.rs           # CCT ↔ xy (locus Planck), Duv — dùng chung P05
  dng.rs           # nội suy mired, neutral↔xy, cam_to_work
  dcp.rs           # parser IIRC + HSM/LookTable eval (CPU)
  lrprofile.rs     # .lrprofile.json (serde + schemars)
  gamut.rs         # compression (N06), mapping Oklab (N18)
  oklab.rs  transfer.rs  measure.rs (ΔE2000, MT-0, MT-1)  icc.rs (moxcms wrapper, LUT bake, cache)
  drt.rs           # NỘI DUNG do SPEC-P05 sở hữu (DRT v1)
crates/literaw-core/src/nodes/{color_base.rs (N05+N06), output.rs (N18), rgb_input.rs (N06-RGB)}
crates/literaw-gpu/shaders/color/{color_base.wgsl, output.wgsl, oklab.wgsl, transfer.wgsl, lut3d.wgsl, bluenoise.wgsl}
crates/literaw-app/src/profiles/{store.rs, commands.rs}   # dev_list_profiles, profile_import_dcp
tools/{dcp-gen, dcp-ref (Python, từ DNG Spec), icc-gen, cc-synth (camera ảo + phổ)}
```

### 2.2 Luồng
```mermaid
flowchart LR
  N04["N04 camera-native (P03)"] --> N05["N05 ×wb_mul (P05)"] --> M["× cam_to_work(T)"] --> GC["gamut compress"] --> HSM["(DCP) HSM/LookTable\nProPhoto HSV, intensity"] --> W["Working Rec.2020 linear"]
  W --> REST["N07…N17 (P05…)"] --> N18
  subgraph N18["N18 Output transform"]
    D["DRT v1 (P05)"] --> T["→ target linear"] --> GM["gamut map Oklab"] --> E["OETF | LUT ICC"] --> Q["quantize + blue-noise"]
  end
  RGB["Ảnh RGB + ICC"] --> R1["moxcms → linear Rec.2020"] --> R2["DRT⁻¹"] --> W
```
N05 (P05) + N06 (P04) là **một kernel** `color_base.wgsl` (shader fusion 02 §3.1); uniform `ColorBaseParams` chứa `wb_mul` (do P05 tính) và phần ma trận/DCP (P04). Cache key fused = hash(`wb`, `profile`, camera model).

## 3. Toán học
### 3.1 Ma trận chuẩn (REQ-P04-02)
Với primaries `(x_r,y_r),(x_g,y_g),(x_b,y_b)` và white `(x_w,y_w)`: `X_i = x_i/y_i, Y_i = 1, Z_i = (1−x_i−y_i)/y_i`; `P = [X_r X_g X_b; 1 1 1; Z_r Z_g Z_b]`; `S = P⁻¹·W_XYZ`; `M_RGB→XYZ = P·diag(S)`.
| Không gian | R | G | B | White |
|---|---|---|---|---|
| Rec.2020 (working) | 0.708, 0.292 | 0.170, 0.797 | 0.131, 0.046 | D65 0.3127, 0.3290 |
| sRGB / Rec.709 | 0.640, 0.330 | 0.300, 0.600 | 0.150, 0.060 | D65 |
| Display P3 | 0.680, 0.320 | 0.265, 0.690 | 0.150, 0.060 | D65 |
| AdobeRGB-compatible (1998) | 0.640, 0.330 | 0.210, 0.710 | 0.150, 0.060 | D65 |
| ProPhoto/ROMM (DCP HSM) | 0.7347, 0.2653 | 0.1596, 0.8404 | 0.0366, 0.0001 | D50 0.3457, 0.3585 |
D50 PCS XYZ = (0.9642, 1.0, 0.8249) (ICC). D65 XYZ = (0.95047, 1.0, 1.08883).

### 3.2 Bradford (REQ-P04-03)
`M_B = [[0.8951, 0.2664, −0.1614], [−0.7502, 1.7135, 0.0367], [0.0389, −0.0685, 1.0296]]`; `ρ = M_B·XYZ_white`; `CAT(s→d) = M_B⁻¹·diag(ρ_d/ρ_s)·M_B`.

### 3.3 Camera model DNG (REQ-P04-04..07) — theo Adobe DNG Specification (1.6/1.7) chương "Mapping Camera Color Space to CIE XYZ Space"
Đầu vào: `CM₁, CM₂` (XYZ→camera), illuminant `T₁ < T₂` (EXIF LightSource → CCT: 17 StdA 2856 K, 21 D65 6504 K, 23 D50 5003 K, 20 D55 5503 K, 22 D75 7504 K, 24 ISO studio tungsten 3200 K, 1 daylight 5500 K, 12–15 F-series theo bảng CIE…), `FM₁, FM₂` (tùy chọn), `AB = CC = I` (Q-P04-09).
```
g(T)   = clamp( (1/T − 1/T₂) / (1/T₁ − 1/T₂), 0, 1 )           # mired
CM(T)  = g·CM₁ + (1−g)·CM₂ ;  FM(T) = g·FM₁ + (1−g)·FM₂
XYZ(xy)= (x/y, 1, (1−x−y)/y)
CN(xy) = CM(T(xy))·XYZ(xy) ;  CN ← CN / CN_G                   # camera neutral, G = 1
Neutral → xy (lặp):  xy₀ = D50 ; loop k≤30: T = CCT(xy_k) ; XYZ = CM(T)⁻¹·CN ; xy_{k+1} = (X,Y)/(X+Y+Z) ; dừng khi |Δxy| < 1e-7
```
Dữ liệu sau N05: `b = diag(m)·c`, `m = 1/CN(xy_w)` (P05). Ma trận cho dữ liệu cân bằng:
```
Có FM:     M_bal = FM(T_w)                                          # FM ánh xạ (1,1,1) → D50 PCS (Y = 1)
Không FM:  M_bal = CAT(xy_w→D50)·CM(T_w)⁻¹·diag(CN) ;  M_bal ← M_bal / (row_Y(M_bal)·[1,1,1])
cam_to_work = M_XYZ→R2020 · CAT(D50→D65) · M_bal
```
Kiểm: `cam_to_work·(1,1,1) = (1,1,1)` (do `M_XYZ→R2020·D65 = (1,1,1)`). LibRaw `cam_xyz` (1 illuminant): `CM₁ = cam_xyz`, `T₁ = 6504 K`, không `CM₂`, không FM → nhánh "không FM". Ý nghĩa thang: trắng cân bằng có `Y = 1` ⇔ kênh G cảm biến chạm bão hòa — mốc cho exposure base (P05).

### 3.4 Gamut compression trong N06 (REQ-P04-08) — cấu trúc tương tự "ACES Reference Gamut Compression" (tài liệu công khai của Academy; tham số LiteRAW)
```
a = max(r,g,b) ; nếu a ≤ 0: rgb ← (0,0,0) (đen thuần; log span 'neg_black')
d_c = (a − c)/a                      # khoảng cách tới trục vô sắc, c ∈ {r,g,b}
d'_c = d_c                             nếu d_c ≤ t
d'_c = t + (d_c − t) / (1 + ((d_c − t)/s)^p)^(1/p)   nếu d_c > t
s = (L − t) / ( ((L − t)/(1 − t))^p − 1 )^(1/p)      # để d = L ↦ d' = 1
c' = a − d'_c·a ;   t = 0.80, L = 1.20, p = 1.2  (một bộ cho cả 3 kênh; hằng số trong AlgoConsts, đổi → impl_version)
Sau cùng: c' ← max(c', 0) chỉ khi d_c > L (ghi chú tường minh, Hiến chương 4.3)
```
Đơn điệu theo d (đạo hàm > 0), liên tục C¹ tại t; không kênh nào giảm (c' ≥ c), nên luminance không giảm; luminance được phép tăng (CHG-011).

### 3.5 DCP (REQ-P04-09..11)
- Tệp TIFF little/big-endian magic `IIRC`/`MMCR` (0x4352). Tag: `UniqueCameraModel 50708`, `ColorMatrix1/2 50721/50722`, `CalibrationIlluminant1/2 50778/50779`, `ProfileName 50936`, `ProfileHueSatMapDims 50937`, `ProfileHueSatMapData1/2 50938/50939`, `ProfileToneCurve 50940` (bỏ qua), `ProfileEmbedPolicy 50941`, `ProfileCopyright 50942`, `ForwardMatrix1/2 50964/50965`, `ProfileLookTableDims 50981`, `ProfileLookTableData 50982`, `ProfileHueSatMapEncoding 51107`, `ProfileLookTableEncoding 51108`, `BaselineExposureOffset 51109`. Giới hạn: tệp ≤ 8 MB, dims hue ≤ 90, sat ≤ 30, val ≤ 30, IFD ≤ 64 entry, không đệ quy SubIFD.
- Áp (CPU & GPU, cùng công thức):
```
pp   = M_R2020→PP · c_work                       # M = M_XYZ→PP · CAT(D65→D50) · M_R2020→XYZ
v = max(pp) ; s = (v − min(pp))/v ; h ∈ [0,6) (HSV chuẩn) ; nếu v ≤ 0 bỏ qua
v_idx = (enc == 1) ? srgb_oetf(v) : v            # trục V của bảng
(ΔH°, Sscale, Vscale) = trilinear(table, h·hueDivs/6 (quấn), s·(satDivs−1), v_idx·(valDivs−1))
h' = h + ΔH/60 ; s' = clamp(s·Sscale, 0, 1) ; v' = v·Vscale
pp' = hsv_to_rgb(h', s', v') ; c_dcp = M_PP→R2020 · pp'
2 illuminant: table = g·HSM₁ + (1−g)·HSM₂ (theo T_w) ; LookTable áp sau HSM, 1 bảng
c_out = c_matrix + (I/100)·(c_dcp − c_matrix), I = profile.intensity ∈ [0,200]
```
- GPU: bảng lưu storage buffer `array<vec4<f32>>` (ΔH, S, V, 0) — kích thước ≤ 90·30·30·16 B ≈ 1.3 MB; trilinear thủ công (texture 3D không quấn hue độc lập trục).

### 3.6 Profile nội bộ `.lrprofile.json`
Schema: `contracts/lrprofile.schema.json` — `{id, name_key, camera_match[], source: "builtin"|"dcp"|"lrprofile", matrices?{cm1,cm2,illum1,illum2,fm1,fm2}, hsm?{dims,encoding,data_b64}, look?{…}, base_ev_offset, license, provenance}`. `camera_matrix` = ma trận từ ảnh, không bảng. `vn_neutral` v0 = `camera_matrix` + `base_ev_offset 0` (identity), id giữ ổn định để sidecar không đổi khi v1 (IMP-COL-006) ra; v1 tăng `impl_version` N06.

### 3.7 Oklab (REQ-P04-16) — Ottosson 2020 (công khai)
`lms = M1'·c_lin`, `M1' = M1·M_R2020→sRGB` (M1, M2 theo bài gốc, áp cho linear sRGB); `lms' = cbrt(lms)` (lẻ: `sign·|x|^⅓`, GPU dùng `pow` + 1 bước Newton để xác định giữa vendor); `Lab = M2·lms'`; `C = √(a²+b²)`, `h = atan2(b,a)`. Nghịch đảo đối xứng.

### 3.8 N18 Output transform (REQ-P04-12..14)
```
1) y = DRT_v1(x_work)                         # SPEC-P05 §DRT; y ∈ [0,1) display-linear Rec.2020
2) t = M_R2020→target · y
3) nếu ∃ t_c ∉ [0,1]  hoặc  C ≥ k·C_b:
     (L,C,h) = OkLCh(y);  C_b = biên gamut đích tại (L,h): chia đôi 8 vòng trên C ∈ [0, C] (kiểm target RGB ∈ [0,1])
     C' = C                                   nếu C ≤ k·C_b
     C' = k·C_b + (1−k)·C_b·tanh((C − k·C_b)/((1−k)·C_b))   ngược lại        (k = 0.99, CHG-0041)
     t = M_R2020→target · OkLCh⁻¹(L, C', h) ; t ← clamp(t, 0, 1)   (sai số chia đôi ≤ C_b/256)
4) e = OETF_target(t)   | hoặc LUT3D_icc(enc(y_mapped))  (tetrahedral; lattice 65³ trong Rec.2020 mã hóa sRGB-TRC, CHG-0040)
5) 8-bit: q = floor(e·255 + bn(x mod 64, y mod 64)) ; bn = blue-noise 64×64 tĩnh (void-and-cluster, sinh offline, license dự án)
   16-bit: q = round(e·65535) ; f32: không lượng tử
```
OETF: sRGB/P3 = IEC 61966-2-1 (đoạn tuyến tính 0.0031308); AdobeRGB-compatible γ = 563/256; Rec.2020 = γ 2.4 (Q-P04-11); ProPhoto (chỉ nội bộ) γ 1.8 đoạn tuyến tính 1/512.
Preview target (REQ-P04-14): `PreviewTarget::from_sink(caps)` → `srgb` | `display_p3`; ICC màn hình chỉ khi `sink.kind = NativeSurface` (đọc qua `GetICMProfileW`/WCS; đổi màn hình → `ctx.display_profile` đổi → N18 key đổi).

### 3.9 Nguồn RGB (REQ-P04-15)
`c_src` → ICC (moxcms, relcol, không BPC) → linear Rec.2020 `y` → `x = DRT⁻¹(min(y, 1 − 2⁻¹⁰))` → working. DRT v1 khả nghịch (P05 chứng minh); mặc định mọi node trung tính ⇒ N18 cho lại `y` ⇒ round-trip.

### 3.10 Phép đo (REQ-P04-16)
- **MT-0 (đo màu cảnh):** `Lab_D50( CAT(D65→D50)·M_R2020→XYZ · (k·x) )`, `Y_n = 1`; `k` = least-squares sao cho `Y` ô xám 19–24 khớp tham chiếu. Dùng cho ColorChecker.
- **MT-1 (parity/golden giữa node):** `Lab_D50( CAT(D65→D50)·M_R2020→XYZ · DRT_v1(x) )`. Không clip sRGB (tránh che sai khác). Ảnh camera-native (P03): trước MT-1 áp `wb_as_shot` + `cam_to_work(camera_matrix)` (**MT-1cam**).
- **Golden ảnh xuất:** theo 04_GOLDEN §3 (giải mã tệp → Lab D50).
- ΔE2000: Sharma, Wu, Dalal (2005), test 34 cặp.

### 3.11 Giao thức ColorChecker (REQ-P04-18)
- **SYN-CC:** phản xạ phổ 24 ô (dữ liệu công khai qua colour-science, Q-P04-12) × illuminant (D65, StdA — CIE) × camera ảo: (a) Luther = tổ hợp tuyến tính CMF CIE 1931; (b) phi-Luther = 3 Gaussian (µ 600/540/460 nm, σ 40/45/35 nm) → sinh mosaic tổng hợp (P03 re-mosaic) với ma trận least-squares → toàn chuỗi.
- **CC-RAW:** ColorChecker Classic chụp bởi dự án, ≥ 6 body (Sony A7 IV, Canon R6 II, Nikon Z6 II, Fujifilm X-T5 (X-Trans), Panasonic S5 II, OM-1), đèn flash/daylight D50–D65 và tungsten StdA, phơi sáng ô trắng ≈ 70–80% bão hòa; tham chiếu Lab = giá trị X-Rite (≥ 11/2014) hoặc đo spectro của chính chart.
- Quy trình: demosaic settled (HQ/M3) → WB từ trung bình ô 20–23 → profile thử → MT-0 → ΔE00 24 ô; báo cáo mean/max + riêng ô da (1, 2 "dark/light skin") cho trục C Beauty model.

## 4. GPU — kernel WGSL
| Kernel | Entry | WG | Vào → Ra | Ghi chú |
|---|---|---|---|---|
| `color/color_base.wgsl` | `color_base` | 16×16 | `rgba16float` N04 → `rgba16float` working | N05 ×wb_mul (P05) + cam_to_work + compress + (DCP HSM/Look qua `override HAS_DCP: bool`) — có thể fuse thêm N07 (P05) |
| `color/output.wgsl` | `output_transform` | 16×16 | working → `rgba8unorm` (preview) / `rgba16uint`/`rgba32float` (export tile) | DRT (include `drt.wgsl` của P05) + gamut map + encode + dither; `override TARGET_KIND`, `USE_LUT` |
| `color/lut3d.wgsl` | (fn) `lut3d_tetra` | — | `texture_3d<f32>` 65³ RGBA16F (CHG-0040) | dùng trong `output_transform` khi `USE_LUT` |
| `color/rgb_input.wgsl` | `rgb_to_working` | 16×16 | `rgba8unorm`/`rgba16unorm` → working | analytic sRGB/P3/AdobeRGB/ProPhoto; ICC khác: CPU moxcms → buffer tuyến tính rồi DRT⁻¹ GPU |
Uniform/binding: `contracts/color_uniforms.wgsl`. `override` constants (pipeline specialization) thay nhánh động → mỗi tổ hợp là 1 pipeline cache (≤ 12 biến thể).

## 5. Cache key & CPU ref
- N05+N06: `blake3(N06 ‖ impl_version ‖ params_hash({wb, profile}) ‖ key(N04) ‖ roi ‖ level ‖ quality ‖ ctx ‖ ext)`, `ext = camera_model_hash` = blake3(ma trận DNG/cam_xyz, illuminant, bảng DCP bytes, lrprofile json canonical). `ctx.working_space = "rec2020_linear"`.
- N18: không `DevelopParams`; key = `N18 ‖ impl_version ‖ key(N17) ‖ roi ‖ level ‖ ctx.display_profile ‖ target ‖ bits ‖ dither ‖ drt_version`. Class `none` (không cache — rẻ).
- ICC transform cache: `HashMap<(src_icc_hash, dst_icc_hash, intent, lut_size), Arc<Lut3d>>` LRU 8 mục.
- CPU ref: `literaw-color` f32 cùng công thức; ma trận dựng f64 rồi ép f32 **một lần** (CPU và GPU dùng cùng mảng f32).

## 6. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | ma trận chuẩn, Bradford, OETF, ΔE2000 Sharma, Lab/Oklab round-trip, NaN, DNG mired/neutral lặp, `cam_to_work` trắng → trắng, compression đơn điệu/identity, gamut map giữ hue, dither xác định | TC-UNIT-COLOR-004…012, -015, TC-UNIT-COLOR-016…023 |
| Fuzz | `dcp_parse` (cargo-fuzz, corpus từ dcp-gen) | TC-UNIT-COLOR-019 |
| Golden | SYN-CC, CC-RAW (khi có), DCP-SYN vs `dcp-ref`, ICC vs moxcms/lcms2, RGB round-trip G6, hồi quy G2 R00/R01 | TC-GOLD-COLOR-001…006 |
| Integration | parity CPU/GPU, profile switch IPC + DCP import, WebView2 color (thủ công), TIFF ProPhoto→sRGB/P3 | TC-INT-COLOR-001…003, TC-INT-PIPE-003, -016, -018, -019 |
| Perf | N06/N18 @L2/L0, LUT bake, profile switch e2e | TC-PERF-COLOR-001…003 |

## 7. Rollout
- S2: §3.1–3.4, 3.7, 3.10 (ma trận, compression, đo) + N06 GPU + N18 analytic sRGB → mở khóa P05 và golden P03.
- S2–S3: DCP, ICC moxcms, RGB input, P3 preview. S8: `vn_neutral` v1 (IMP-COL-006) → gate REQ-P04-18.
- Đổi working space sau phát hành = thay `ctx.working_space` → mọi cache miss; sidecar không đổi (params không phụ thuộc không gian số).

## 8. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| moxcms thiếu năng lực ghi ICC/LUT profile | TB | Spike T-P04-08; `tools/icc-gen` + lcms2 fallback |
| WebView2 không color-manage canvas | TB | Q-P04-07; N18 có sẵn đường ICC màn hình |
| `pow/cbrt` khác vendor → parity | TB | Newton refine; f32; ngưỡng p95 |
| Lệch xy↔CCT gần locus xa (CCT < 2000 / > 50000 K) | Thấp | Kẹp T ∈ [1667, 100000] K; test biên |
| DCP người dùng cho camera khác | Thấp | Cảnh báo UI (không chặn) |

## 3. Contracts — ánh xạ template
Contracts nằm trong thư mục `contracts/` của spec này (xem spec.md §7 Dữ liệu & hợp đồng) và các mục kernel/cache key phía trên.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «6. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «7. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «8. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
