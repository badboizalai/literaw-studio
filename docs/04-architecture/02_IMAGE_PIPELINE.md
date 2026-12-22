# 02 — Image Pipeline (đồ thị xử lý ảnh)

- **Mục đích:** Đặc tả đầy đủ từng node: thuật toán, GPU/CPU, chi phí, cache key, schema tham số; chiến lược preview pyramid, invalidation, tile export, ngân sách bộ nhớ.
- **Phạm vi:** `literaw-core`, `literaw-gpu`, `literaw-color`, `literaw-raw`.
- **Chủ sở hữu:** Tech Lead + Imaging/Color Scientist
- **Trạng thái:** Draft
- **Liên kết:** [01_ARCHITECTURE_OVERVIEW](01_ARCHITECTURE_OVERVIEW.md), [03_COLOR_SCIENCE](03_COLOR_SCIENCE.md), [05_RETOUCH_ENGINE](05_RETOUCH_ENGINE.md), [06_DATA_MODEL_FORMATS](06_DATA_MODEL_FORMATS.md)

## 1. Đồ thị tổng thể
```mermaid
flowchart TD
  N0["N00 Decode (LibRaw)\nBayer/X-Trans mosaic u16"] --> N1["N01 Black/White level + CFA normalise"]
  N1 --> N2["N02 Lens: vignette + CA + distortion (lensfun)"]
  N2 --> N3["N03 Raw denoise (classical / AI) — tùy chọn"]
  N3 --> N4["N04 Demosaic\nHQ (Menon 2007)|RCD (Bayer), Markesteijn-3 (X-Trans)"]
  N4 --> N5["N05 White balance (cam multipliers)"]
  N5 --> N6["N06 Camera matrix -> working space\n(linear Rec.2020 float16, DEC-019)"]
  N6 --> N7["N07 Exposure (2^(ev+base_ev), fused color_base N05–N07)"]
  N7 --> N8["N08 Tone: HL/Sh/Whites/Blacks\n(local Laplacian / guided filter) + Contrast"]
  N8 --> N9["N09 Tone curve (RGB + per-channel; encode/decode quanh LUT, không DRT — Q-P05-03)"]
  N9 --> N10["N10 Presence: Texture/Clarity/Dehaze"]
  N10 --> N11["N11 HSL 8 kênh + Vibrance/Saturation"]
  N11 --> N12["N12 Color grading 3-way (+ blending/balance)"]
  N12 --> N13["N13 Look: camera profile / film sim / LUT 3D (skin-aware)"]
  N13 --> N14["N14 Local adjustments (mask stack)"]
  N14 --> N15["N15 Retouch layers (heal/clone, skin, D&B, liquify)"]
  N15 --> N16["N16 Effects: grain, vignette, glow/halation"]
  N16 --> N17["N17 Geometry: crop/straighten/perspective"]
  N17 --> N18["N18 Output transform: DRT v1 → ICC (sRGB/P3/AdobeRGB) + gamut map"]
  N18 --> N19["N19 Output sharpening + resize"]
  N19 --> N20["N20 Encode (JPEG/TIFF/PNG/WebP/HEIF)"]
  MASK["Mask Service\n(brush/linear/radial/lum/color/AI)"] -.-> N14
  MASK -.-> N15
  AI["AI Service"] -.-> MASK
  AI -.-> N3
```
Ghi chú thứ tự: Geometry (N17) đặt **sau** local/retouch để mask & brush định nghĩa trong không gian ảnh gốc (toạ độ chuẩn hóa 0..1 theo ảnh sau lens, trước crop). Khi render preview, crop áp dụng bằng biến đổi ở shader lấy mẫu của N14–N16 (tránh render ngoài khung). Liquify (trong N15) cần chạy ở không gian pre-crop.

## 2. Quy ước chung
- **Định dạng nội bộ:** `RGBA16Float` (working) trên GPU; mosaic `R16Uint` / `R32Float`; mask `R8Unorm`/`R16Float`; LUT `texture_3d<f32>` 33³ (RGBA16F).
- **Không gian làm việc:** linear **Rec.2020** D65 (DEC-019), scene-referred, giá trị ≥ 0 không clamp. Lý do & chi tiết: 03_COLOR_SCIENCE.
- **Cache key:** `key(node) = blake3( node_id ‖ schema_ver ‖ canonical_json(params_subtree) ‖ key(input_nodes) ‖ roi/scale )`. `Interactive` và `Settled` có `scale` khác nhau → key khác.
- **Chi phí** ghi cho **24 MP trên GPU tham chiếu** (RTX 3050 / ~9 TFLOPS; iGPU Iris Xe ≈ ×3–4 chậm hơn) ở full-res; preview 2.5 MP ≈ /10.
- Tham số: tên theo `snake_case`, range khai báo trong `ParamSchema` (sinh từ 1 file `params.schema.json` dùng chung Rust ↔ TS ↔ tooltip).

## 3. Chi tiết từng node
> Cột "Cache" = có lưu texture trung gian trong NodeCache hay không (★ = điểm cache ưu tiên cao, vì phía sau đổi nhiều nhất).

| ID | Node | Thuật toán | Nơi chạy | Chi phí 24MP | Cache | Tham số (schema rút gọn) |
|---|---|---|---|---|---|---|
| N00 | Decode | LibRaw `unpack()` (không `dcraw_process`); lấy mosaic thô, `color_matrix`, WB multipliers, black/white, lens info. Embedded JPEG → thumbnail/cull | CPU (rayon) | 120–300 ms (CR3/ARW), RAF X-Trans 200–400 ms | ★ (CPU RAM, 48MB) | `{source: path, hash}` (không phải tham số người dùng) |
| N01 | Black/White level | `(v − black_per_channel)/(white − black)`; xử lý pattern black khác nhau theo kênh CFA; clamp âm→0 sau trừ nhiễu pattern | GPU compute (1 pass) | < 1 ms | không | – (từ metadata) |
| N02 | Lens correction | lensfun: vignetting (poly), TCA (poly), distortion (ptlens). Vignette & TCA áp ở mosaic/RGB; distortion áp ở bước sampling cuối N17 (gộp với crop, 1 lần resample) | GPU | 3–6 ms | không | `lens:{enable, profile_id|auto, distortion:%, vignette:%, ca:bool}` |
| N03 | Denoise | (a) cổ điển: **wavelet (À trous) 4 scale** theo luminance/chroma, ngưỡng theo ISO model (Poisson-Gauss noise profile hiệu chỉnh theo camera); (b) AI: tile 512² overlap 32 trên mosaic/linear RGB (xem 04) | GPU (a) / ONNX (b) | (a) 15–30 ms; (b) 1.5–6 s | ★ | `denoise:{luma:0–100, luma_detail, chroma:0–100, mode:"classic"\|"ai", ai_strength}` |
| N04 | Demosaic | **Bayer:** RCD (mặc định, nhanh) / HQ (Menon 2007 clean-room; chất lượng, chọn khi export & zoom 100%; `amaze` chỉ còn là alias khi nạp — DEC-024). **X-Trans:** Markesteijn 1-pass cho preview, 3-pass cho export; đều là compute shader theo tile 64×64 với shared memory. Half-size mode (binning 2×2) cho preview nhanh | GPU | RCD 8 ms; HQ 22 ms; Markesteijn-3 60–90 ms; half-size 1 ms | ★★ (output RGBA16F 192MB @24MP) | `demosaic:{algo:"auto"\|"rcd"\|"hq"\|"markesteijn1"\|"markesteijn3", false_color_suppress:0–3}` |
| N05 | White balance | Nhân multipliers camera (R,G,B) từ temp/tint: ánh xạ (temp,tint)→xy→CCT→multipliers qua ma trận camera đã nội suy giữa 2 illuminant (DNG: A & D65). Slider hiển thị theo K và tint (−150..150) | GPU (point op) | < 1 ms | gộp N05+N06 (1 pass) | `wb:{mode:"as_shot"\|"auto"\|"custom"\|"picker", temp_k:2000–50000, tint:-150..150}` |
| N06 | Camera→Working | `M = M_work←XYZ_D50 · Bradford(adapt) · M_XYZ←cam(interp(T))` ; áp dụng DCP HueSatMap/LookTable nếu có profile (03). Gamut-compress nhẹ giá trị âm | GPU | < 1 ms (+3D LUT lookup ≈ 2 ms) | ★ (output của chuỗi N04–N06 = "scene-linear base") | `profile:{id:"camera_matrix"\|"vn_neutral"\|"dcp:<hash>", intensity:0–100}` |
| N07 | Exposure | `rgb *= 2^(ev+base_ev)`, fused vào color_base N05+N06+N07. Giai đoạn H (`exposure.hl_reconstruct: "off"\|"clip"\|"opposed"`, thuật toán tự thiết kế `HighlightStage`) chạy **cuối N04** theo `CHG-003` / `DEC-036`; N07 không đọc `hl_reconstruct` | GPU | 1–3 ms | không | `exposure:{ev:-5..5}` |
| N08 | Tone (HL/Sh/W/B/Contrast) | **Local tone mapping bằng Laplacian pyramid cục bộ** (Paris 2011) *hoặc* **guided filter** (r tỉ lệ 1.5% cạnh dài, ε=0.02) trên luminance (log). Highlights/Shadows: remap detail-preserving: `L' = base' + detail`, `base' = f_hl(base)·f_sh(base)`. Whites/Blacks: điểm trắng/đen mềm. Contrast: S-curve pivot 0.18 trong log, độ mạnh kiểm soát. `tone.method = "auto"` dùng **guided filter ở mọi Quality** (preview = export, không nhảy khi settle — `Q-P05-10`); `"llf"` (Fast LLF `K = 8, σ_r = 1 EV`) là lựa chọn tường minh | GPU (pyramid 6–8 level; 12 pass) | Local Laplacian 45–80 ms; guided 12 ms | ★ | `tone:{highlights,shadows,whites,blacks,contrast: -100..100, method:"auto"\|"llf"\|"guided"}` |
| N09 | Tone curve | Spline đơn điệu (Fritsch-Carlson / PCHIP) tối đa 16 điểm × 4 curve (RGB, R, G, B), bake thành LUT 1D 4096 entry; áp trong không gian encode quanh LUT (encode trước, decode sau — không có DRT ở N09; DRT chỉ ở N18, Q-P05-03) | GPU (1D LUT) | < 1 ms | gộp N09–N12 nếu ≥ 3 node unchanged (shader fusion) | `curve:{rgb:[[x,y]..], r:[..], g:[..], b:[..], point_curve_preset}` |
| N10 | Texture/Clarity/Dehaze | Texture: tăng biên tần số mịn (DoG σ≈1–2px relative) có bảo vệ da (giảm 50% trên mask da khi bật `skin_protect`). Clarity: unsharp mask bán kính lớn (σ≈2.5% cạnh) trên L, theo mid-tones. Dehaze: dark channel prior (patch 15×15 → refine guided) → ước lượng truyền t, A | GPU | 8 / 10 / 25 ms | không | `presence:{texture,clarity,dehaze:-100..100, skin_protect:bool}` |
| N11 | HSL & Vibrance | Thứ tự thực thi: **Vibrance → Saturation** (SPEC-P05, `REQ-P05-17b`, hàm `vibsat_apply`) → **HSL 8 dải** (SPEC-P07, `REQ-P07-01`), trên cùng không gian **OkLCh** (từ linear Rec.2020). 8 dải hue (Đỏ, Cam, Vàng, Lục, Aqua, Lam, Tím, Magenta) với **hàm trọng số cosine mềm** trên hue; H/S/L offset mỗi dải. Vibrance: tăng sat theo `(1−sat)^γ` nhân trọng số bảo vệ da `w_skin` (band Oklab tâm 58°, nửa rộng 22°, mềm 10° — `Q-P05-09`). Saturation global | GPU (OkLCh conversion ≈ 3 ms) | 4 ms | không | `hsl:{red..magenta:{h,s,l:-100..100}}, vibrance, saturation` |
| N12 | Color grading | 3-way (Shadows/Mids/Highlights wheels: hue 0–360, sat 0–100, lum) + Global; `blending 0–100`, `balance -100..100`; tách vùng theo luminance mềm (smoothstep) | GPU | 2 ms | không | `grading:{shadows,mids,highlights,global:{h,s,l}, blending, balance}` |
| N13 | Look/Profile/LUT | **Film sim** (03): chuỗi `tone-curve film → 3D LUT (33³, tetrahedral interpolation) → grain/halation ở N16`. LUT `.cube` 17³–65³ được resample về 33³ khi nạp. **Skin-aware**: `out = lerp(lut(c), c, w_skin(hue,chroma,L)·protect)` | GPU | 2–3 ms | không | `look:{lut_id, amount:0–200, skin_protect:0–100, film_sim:{id, grain, halation}}` |
| N14 | Local adjustments | Danh sách ≤ 32 mask; mỗi mask: `shape(mask texture R8)` × `feather` × bộ điều chỉnh (exposure, contrast, HL, Sh, temp, tint, sat, clarity, texture, dehaze, noise, sharp, color tint). Brush = stroke list → rasterize lên atlas R8 1/2 res (≥ 1/1 khi zoom ≥100%). Linear/Radial = công thức giải tích trong shader. Luminance/Color range = hàm trên pixel (smoothstep) + guided-filter refine. AI mask (04) = texture cache. Hợp nhất mask thành **mask atlas** để 1 shader áp mọi mask | GPU | 0.5 ms/mask đơn giản; 6–10 ms khi có clarity/dehaze cục bộ | ★ mask textures | `masks:[{id,type,params,adjust:{...},invert,opacity,feather,combine:"add"\|"sub"\|"intersect"}]` |
| N15 | Retouch layers | Heal/Clone (Poisson blend / patch-match nhẹ), skin smoothing, D&B, frequency separation, blemish, eye/teeth, liquify mesh. Chi tiết 05 | GPU + CPU + AI | 20–120 ms | ★ (kết quả nặng, chỉ tính lại khi retouch đổi) | `retouch:{layers:[{type,params,mask_ref}]}` |
| N16 | Effects | Grain: noise Perlin+blue-noise theo luminance, kích thước theo độ phân giải **xuất** (không theo preview → grain nhất quán) ; Vignette (post-crop, midpoint/feather/roundness); Halation/Glow: bright-pass → blur Kawase đa tầng → tint đỏ-cam → screen blend | GPU | 5–15 ms | không | `effects:{grain:{amount,size,roughness}, vignette:{amount,midpoint,feather,roundness}, glow:{amount,radius,threshold,tint}}` |
| N17 | Geometry | Ma trận affine+perspective (crop, rotate, keystone V/H, aspect) + distortion từ N02 gộp thành **1 lần resample** Lanczos-3 (export) / bilinear (preview) | GPU | 6 ms | không | `geometry:{crop:{x,y,w,h,angle,aspect}, perspective:{v,h,rotate,scale}}` |
| N18 | Output transform | Working → **DRT v1** (SPEC-P05 `REQ-P05-18`, `Q-P05-03`) → XYZ/target gamut (sRGB/Display P3/AdobeRGB/Rec2020) → **gamut mapping** (chroma-reduce giữ hue, ΔE≈0 trong gamut) → OETF → quantize 8/16-bit với **blue-noise dither** | GPU | 2 ms | không | `output:{space:"srgb"\|"p3"\|"adobe"\|"rec2020", icc_embed:bool, bit_depth:8\|16, intent:"relcol"\|"perceptual"}` |
| N19 | Sharpen & resize | Resize: Lanczos-3 / Mitchell. Output sharpening: USM trên L (σ theo kích thước ra & loại: screen/matte/glossy), có noise-aware mask, **bỏ qua vùng da** nếu `skin_protect` | GPU | 8 ms | không | `export:{resize:{mode,long_edge,percent,dpi}, sharpen:{for:"screen"\|"matte"\|"glossy", amount:"low"\|"std"\|"high"}}` |
| N20 | Encode | JPEG (turbojpeg, 4:4:4 option), TIFF 8/16, PNG, WebP, HEIF/AVIF (libheif); ICC + EXIF + XMP ghi kèm. Chạy rayon trên tile band | CPU | JPEG 24MP ~ 90 ms (4 thread) | không | `export:{format,quality,subsampling,metadata:{keep,strip_gps}, watermark}` |

### 3.1 Shader fusion
Các point-op liền nhau không cần texture trung gian: N05+N06, N07, N09, N11, N12, N13 được **biên dịch thành 1 compute shader** ("Color Mega-Pass") bằng template WGSL với `override` constants/specialization theo node bật. Mục tiêu: giảm 6 lượt đọc/ghi 192MB thành 1. Ngưỡng: fusion bật khi tổng node point-op ≥ 3; cache boundary đặt trước & sau Mega-Pass.

### 3.2 Phụ thuộc không gian (cần halo)
| Node | Halo (px @ scale) | Ghi chú |
|---|---|---|
| N04 Demosaic HQ | 16 | tile 64+2·16 |
| Markesteijn-3 | 24 | |
| N03 wavelet 4 scale | 2^4·2 = 32 | |
| N08 LLF 8 level | 2^8 → dùng pyramid toàn ảnh, tile export dùng **ảnh thấp tần tính toàn cục** (xem §6.3) | |
| N10 Clarity | 3σ ≈ 3·2.5% cạnh | dùng pyramid |
| N16 glow | 4·σ_max | |
| N19 sharpen | 3σ | |

## 4. Preview pyramid
```mermaid
flowchart LR
  FULL["L0: full-res RGBA16F (lazy, tile, chỉ khi zoom ≥ 100% hoặc export)"]
  L1["L1: 1/2 (≈ 6 MP @24MP)"]
  L2["L2: 1/4 (≈ 1.5 MP) — mặc định fit-screen"]
  L3["L3: 1/8 (≈ 0.4 MP) — Interactive khi kéo slider"]
  L4["L4: thumbnail 1/16"]
  FULL --> L1 --> L2 --> L3 --> L4
```
- **Pyramid dựng ngay sau N04 (demosaic) → áp dụng đồ thị trên level được chọn**, thay vì render L0 rồi downscale. Mỗi level có node cache riêng (`scale` nằm trong cache key).
- Khởi động ảnh: (1) embedded JPEG hiển thị tức thì (≈150 ms, màu sRGB, đánh dấu "preview"); (2) demosaic half-size trực tiếp từ mosaic (binning, ≈ 40 ms GPU + 120–300 ms decode) → L2 → thay thế (target < 1.0 s); (3) nền: full demosaic L1/L0 cho zoom.
- Chọn level: `level = clamp(floor(log2(image_px_per_screen_px)), 0, 4)`; Interactive thêm +1 level.
- Zoom ≥ 100%: render **vùng viewport** (+ halo) từ L0, tile 512², cache LRU 64 tile.

## 5. Node cache & invalidation
```mermaid
flowchart LR
  P["ParamStore patch\n(path='tone.shadows')"] --> M["PathToNodeMap\n(prefix match)"]
  M --> D["mark dirty: N08"]
  D --> DOWN["propagate dirty -> N09..N20 (downstream)"]
  DOWN --> SCH["RenderScheduler: chạy từ node dirty đầu tiên,\nđọc input từ cache của node liền trước"]
```
- `PathToNodeMap` (tĩnh): `wb.*→N05`, `profile.*→N06`, `exposure.*→N07`, `tone.*→N08`, … `masks[i].*→N14` (chỉ mask i nếu node hỗ trợ per-mask cache).
- Cache chính tại ★. Chính sách: **LRU theo bytes**, ngân sách = `min(0.45·VRAM, 1.5 GB)`; ưu tiên giữ (a) output N04–N06 (scene-linear base) (b) output N08 (c) mask textures. Khi vượt ngân sách: evict level lớn trước, giữ L2/L3.
- Khi dirty xuất phát từ N08 trở đi, chi phí slider = N08…N19 ở L2/L3 (≈ 25–35 ms → 30 FPS trên iGPU, ≥ 60 FPS dGPU ở L3).
- Undo/redo: đổi `ParamStore`; cache theo content-hash nên **trúng cache** khi quay lại trạng thái cũ (miễn chưa bị evict).

## 6. Tile-based export
### 6.1 Thuật toán
```mermaid
flowchart TD
  A["Decode mosaic (CPU RAM)"] --> B["Global passes (toàn ảnh, tần số thấp)\n- WB stats, N08 low-freq base ở 1/8 res, N10 base, Dehaze airlight"]
  B --> C["Lặp tile 1024² + halo H (theo bảng 3.2)"]
  C --> D["Upload mosaic tile -> N01-N07 -> N08..N19 trên tile"]
  D --> E["Readback tile đã sharpen/quantize (8/16-bit)"]
  E --> F["Ghép vào band buffer -> encode theo dải (JPEG strip / TIFF strip)"]
  F --> C
```
- Kích thước tile 1024² (GPU yếu: 512²); halo H = max(halo các node bật) làm tròn lên bội 16.
- Node cần ngữ cảnh toàn cục (N08 base, dehaze, auto tone stats) tính **một lần** ở 1/8 res rồi sample (bilinear) — kết quả tile ≈ giống full-image (sai khác ΔE00 < 0.3, kiểm thử bằng golden test "tile vs. full" ở ảnh 24MP).
- Retouch/liquify (N15): liquify warp áp ở bước **sampling** tile (mesh field low-res, tile đọc với halo = max displacement); heal/clone: patch nguồn nằm trong halo hoặc fetch từ L0 cache (CPU).
- Pipeline hóa 3 giai đoạn: upload (tile n+1) ‖ compute (tile n) ‖ readback+encode (tile n−1), double buffer.
- Hủy: kiểm tra mỗi tile. Tiến độ: `export://progress {job_id, done_tiles, total, eta_s}`.

### 6.2 Throughput mục tiêu
| Ảnh | GPU tham chiếu (dGPU) | iGPU (Iris Xe) | CPU path (fallback) |
|---|---|---|---|
| 24 MP | ≤ 0.9 s + encode | ≤ 2.5 s | ≤ 9 s |
| 61 MP | ≤ 2.3 s | ≤ 6.5 s | ≤ 24 s |
| 102 MP | ≤ 3.8 s | ≤ 11 s | ≤ 40 s |
(không tính AI denoise)

### 6.3 Tính toàn cục cho tile
- Low-frequency base của LLF: dựng pyramid đầy đủ ở 1/8 res (≈ 1.5MP cho 102MP→ 1.6 MP) một lần, giữ trong VRAM, mỗi tile truy cập qua sampler với toạ độ chuẩn hóa.

## 7. Ngân sách bộ nhớ
Kích thước tham chiếu: 24MP = 6000×4000 (24.0M px), 61MP = 9504×6336 (60.2M px), 102MP = 11648×8736 (101.8M px).
`RGBA16F = 8 B/px`, mosaic `u16 = 2 B/px`, `RGBA8 = 4 B/px`.

| Hạng mục | 24 MP | 61 MP | 102 MP | Công thức |
|---|---|---|---|---|
| Mosaic u16 (CPU RAM) | 48 MB | 120 MB | 204 MB | px·2 |
| LibRaw working (RawProcessor buffers + metadata) | ~60 MB | ~150 MB | ~250 MB | px·2 + overhead |
| Demosaic full RGBA16F (L0) | 192 MB | 482 MB | 814 MB | px·8 |
| L1 (1/2) | 48 MB | 120 MB | 204 MB | /4 |
| L2 (1/4) | 12 MB | 30 MB | 51 MB | /16 |
| L3 (1/8) | 3 MB | 7.5 MB | 13 MB | /64 |
| LLF pyramid trên L2 (×1.33 ·2 kênh L) | ~12 MB | ~30 MB | ~54 MB | |
| Node cache preview (≈ 4 texture L2 + 2 L3) | ~55 MB | ~130 MB | ~220 MB | |
| Mask atlas (8 mask × R8 L1) | 24 MB | 60 MB | 100 MB | px/4·8 |
| **Edit session ≈ (không tải L0)** | **~210 MB** | **~460 MB** | **~750 MB** | mosaic+L1..L3+cache+mask |
| **Zoom 100% (+L0 tile cache 64×512² RGBA16F=134 MB)** | +134 MB | +134 MB | +134 MB | |
| **Export tile 1024²+halo 64 (1152²×8B = 10.6 MB) × ~10 buffer** | 106 MB VRAM | 106 MB | 106 MB | không phụ thuộc kích thước ảnh |
| Export band encode buffer (cao 1024 × W × 3 B) | 18 MB | 29 MB | 36 MB | |
| Export (không L0): **VRAM đỉnh** | ~0.3 GB | ~0.35 GB | ~0.4 GB | |
| Export (nếu naive full-res ping-pong 3 texture) | 576 MB | 1.45 GB | 2.4 GB | → lý do **bắt buộc tile** cho ≥ 61MP |

Ngân sách tổng cho phép:
| Mục | Budget |
|---|---|
| RAM idle (không ảnh) | ≤ 350 MB (webview ≈ 150, Rust ≈ 60, wgpu context ≈ 80, dư) — NFR < 400 MB |
| RAM với 1 ảnh 24MP đang edit | ≤ 800 MB |
| RAM với ảnh 102MP | ≤ 1.8 GB (mosaic + session + decode transient) |
| VRAM interactive | ≤ 0.45 · VRAM, tối đa 1.5 GB; iGPU dùng shared memory: cache budget = min(0.25·RAM, 1 GB) (Follow-up P04) |
| AI model resident | ≤ 600 MB tổng (xem 04), unload sau 60 s không dùng |
Khi vượt: (1) evict L1/L0 tile, (2) hạ preview xuống L3, (3) cảnh báo "ảnh lớn, chế độ tiết kiệm RAM".

## 8. Kiểm thử pipeline (tóm tắt, chi tiết ở 08-qa)
- **Golden image:** mỗi node có ảnh vào cố định (testdata/, git-lfs) & ảnh ra chuẩn; so sánh ΔE2000 (mean < 0.5, p99 < 2.0) + SSIM > 0.995; sai khác GPU vendor cho phép nới tolerance (WARP/dzn vs thật).
- **Property test (proptest):** node ở tham số trung tính = identity (±1 LSB 16-bit); exposure +x rồi −x ≈ identity; tile vs full-image.
- **Bench (criterion):** mỗi node + toàn đồ thị @ L2/L0 → xuất JSON, so ngưỡng hồi quy ±10%.
