---
id: PLAN-P03
spec: SPEC-P03
status: Draft
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P03 Demosaic GPU

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 3.1–3.3 Ngân sách | Bảng §5 spec theo Tier A/B/C (DEC-023); criterion GPU timestamp; baseline + gate 10%. |
| 4.1 Float tuyến tính | N01/N04 f32, đầu ra RGBA16F camera-native linear, không gamma. |
| 4.2 Golden + CPU ref | Mỗi thuật toán có CPU ref cùng công thức; golden parity + ground-truth CPSNR. |
| 4.3 Không clip ngầm | Không kẹp trên ở N01/N04; giá trị > bão hòa giữ nguyên + mặt nạ clip kênh A; chỉ kẹp dưới 0 (ghi rõ, Q-P03-11). |
| 8.2, 9.1 License/clean-room | Không link/copy GPL (RT, darktable, RCD gốc); đặc tả ý tưởng §3 viết từ mô tả công khai + bài báo; LibRaw chỉ làm oracle test. Mỗi PR có mục "Nguồn tham khảo". |
| 10.1 Test-first | Mỗi task GPU bắt đầu bằng test CPU-ref + golden (tasks.md). |
| 12.1 Không crash | ε trong mọi phép chia; OOM → giảm tile → `ExecError::Oom`; không panic. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-core/src/nodes/demosaic/        # CPU reference + logic chung (không phụ thuộc wgpu)
  mod.rs            # DemosaicAlgo, resolve_algo, DemosaicNode/NormalizeNode impl NodeExec::run_cpu
  normalize.rs      # N01 CPU
  pad.rs            # phản xạ bảo toàn pha CFA
  halfsize.rs       # superpixel 2×2 / 3×3
  rcd.rs  hq.rs  markesteijn.rs  falsecolor.rs
  tile.rs           # TilePlan (halo, CFA phase)
crates/literaw-gpu/src/nodes/demosaic.rs        # NodeExec::run_gpu: PassBuilder, bind groups, dispatch
crates/literaw-gpu/shaders/demosaic/*.wgsl      # kernel (§4); naga validate ở build.rs (IMP-GPU-003)
crates/literaw-testkit/src/{mosaic_synth.rs, demosaic_metrics.rs}   # re-mosaic GT, CPSNR, zipper, false color, maze
crates/literaw-golden/tests/demosaic_*.rs       # golden + parity (TC-GOLD-DEMOS-*, TC-INT-PIPE-001/002)
tools/libraw-oracle/                             # (dev-only) dcraw_process AHD / X-Trans 3-pass để báo cáo (Q-P03-03)
```

### 2.2 Luồng dữ liệu
```mermaid
flowchart LR
  RI["RawImage (P01)\nmosaic u16, cfa, black_per_cfa, white, wb_as_shot"] --> UP["Upload R16Uint\n(staging, 1 lần/ảnh, cache N00 CPU)"]
  UP --> N01["N01 normalize\nf32, ×wb_ref, pad CFA"]
  N01 --> A{"algo_resolved"}
  A -->|halfsize| HS["superpixel 2×2 / 3×3"]
  A -->|rcd| RCD["RCD 6 pass"]
  A -->|hq| HQ["HQ-Bayer 4–5 pass"]
  A -->|m1/m3| MK["Markesteijn 6–9 pass"]
  HS & RCD & HQ & MK --> FC["false-color median (HQ, M1/M3)"]
  FC --> H["Giai đoạn H: HL reconstruct (SPEC-P05, tuỳ hl_reconstruct)"]
  H --> FIN["finalize: ÷wb_ref, mặt nạ clip → A, RGBA16F"]
  FIN --> OUT["N04 output (cache ★★) → P11 pyramid"]
```
- **Tại sao nhân `wb_ref` (as-shot) trước demosaic rồi gỡ ra sau:** các thuật toán dựa trên tỉ lệ/chênh màu (RCD, Markesteijn) giả định các kênh đã cân bằng xấp xỉ; nếu demosaic trên dữ liệu chưa cân bằng sẽ sinh màu giả ở cạnh. Dùng WB **as-shot** (hằng số theo ảnh, không phải WB người dùng) → kết quả N04 **không phụ thuộc slider WB** → cache ★★ giữ được khi kéo Temp/Tint (P02 AC-P02-08). Đầu ra chia lại `wb_ref` để hợp đồng N04 = camera-native; N05 (P05) áp WB người dùng đầy đủ.
- Upload: mosaic `u16` → texture `R16Uint` (`texture_2d<u32>`, `textureLoad`) — `r16uint` không phải định dạng storage trong WebGPU core nhưng load qua sampled texture hợp lệ. Mosaic GPU được giữ trong cache (class `high`, 2 B/px) để demosaic lại khi đổi thuật toán/ROI.
- Thứ tự với N02 (lens vignetting) — trong graph N01 → N02 → N04: N02 xử lý trên mosaic chuẩn hóa f32 (P10). Khi N02 tắt (mặc định chưa có lens profile), N04 đọc thẳng output N01. Denoise cổ điển **không** còn trước N04: nó là N04N, chạy sau N04 trên RGB (CHG-005, DEC-054); N04 không giả định đầu vào đã khử nhiễu; TCA thực hiện ở N17.

### 2.3 Giải quyết thuật toán (REQ-P03-08/09)
```
resolve_algo(method, cfa, quality, level, first_frame):
  if first_frame                         -> HalfSize
  m = match method { auto: (quality, level) ; explicit: method }
  auto: Interactive                      -> Bayer: Rcd       | XTrans: Mk1
        Settled & level ≥ 1              -> Bayer: Rcd       | XTrans: Mk1
        Settled & level = 0 | Export     -> Bayer: Hq        | XTrans: Mk3
  explicit không hợp CFA: Rcd↔Mk1, Hq(amaze)↔Mk3 (+ warn 1 lần/phiên)
```
`algo_resolved` (u8) + `impl_version(algo)` đi vào **key ext** của N04 (§6).

## 3. Thuật toán (đặc tả ý tưởng clean-room)
Ký hiệu: `m(p)` mosaic sau N01 (đã ×`wb_ref`, f32, ≥ 0), `c(p)` màu CFA tại p, `ε = 1e-5`, `N,S,E,W` lân cận ±1 theo trục, `p+k·d` dịch k bước theo hướng d. Mọi hằng số dưới đây là **lựa chọn của LiteRAW**, được hiệu chỉnh bằng CPSNR (T-P03-02), không lấy từ mã tham chiếu.

### 3.1 N01 normalize (REQ-P03-01, -10)
```
m(x,y) = max(0, (v(x,y) − black[i]) · inv_range[i]) · wb_ref[c],  i = (y mod P)·P + (x mod P), P ∈ {2,6}
inv_range[i] = 1 / (white − black[i])
Pad: x' = reflect(x) với reflect giữ pha: x<0 → x' = −x + 2·P·⌈?⌉ sao cho (x' mod P) = (x mod P);
     cụ thể x' = (−x − 1) + P·k_min, chọn k nhỏ nhất làm x' ≥ 0 và x' ≡ x (mod P)  [ảnh ≥ 2P px]
```

### 3.2 RCD — Ratio Corrected Demosaicing (Bayer) — nguồn ý tưởng: L. Sanz Rodríguez (2017), mô tả công khai (README tác giả, RawPedia "Demosaicing"); mã gốc GPL-3 → **không đọc khi cài đặt**
1. **Phân biệt dọc/ngang (V/H):** gradient bình phương bậc 1 và bậc 2 theo trục:
   `g_v(p) = (m(N) − m(S))² + ¼·(2m(p) − m(p−2ŷ) − m(p+2ŷ))²`, tương tự `g_h`.
   `V(p) = Σ_{k=−1..1} g_v(p+kŷ)`, `H(p) = Σ_{k=−1..1} g_h(p+kx̂)`; `d(p) = V/(V+H+ε)` ∈ [0,1] (1 = biến thiên dọc mạnh → nội suy ngang).
   Tinh chỉnh tại p ∈ {R,B}: `d̄ = mean(d(N),d(S),d(E),d(W))`; nếu `|d̄ − ½| > |d(p) − ½|` thì `d(p) ← d̄`.
2. **Lọc thông thấp CFA** (xấp xỉ "độ sáng" trộn kênh): `L(p) = (4m(p) + 2Σ_{N,S,E,W} m + Σ_{chéo} m)/16`.
3. **Green tại R/B (hiệu chỉnh tỉ lệ):** với mỗi hướng `δ ∈ {N,S,E,W}`:
   `Ĝ_δ = m(p+δ) · 2L(p) / (L(p) + L(p+2δ) + ε)`; trọng số `w_δ = 1/(ε + |m(p) − m(p+2δ)| + |m(p+δ) − m(p−δ)|)`.
   `Ĝ_V = (w_N Ĝ_N + w_S Ĝ_S)/(w_N + w_S)`, `Ĝ_H` tương tự; `G(p) = (1 − d)·Ĝ_V + d·Ĝ_H`; kẹp `G ∈ [min, max]` của 4 green lân cận ±25% biên (chống overshoot).
4. **Phân biệt chéo P/Q** tại R/B: như bước 1 với hướng chéo (NW–SE = P, NE–SW = Q) → `q(p)`.
5. **R tại B / B tại R (chênh màu chéo):** `R(p) = G(p) − [(1−q)·mean_w(G−R | NW,SE) + q·mean_w(G−R | NE,SW)]` (trọng số như bước 3 theo chéo). Đối xứng cho B.
6. **R/B tại G:** `R(p) = G(p) − [(1−d̃)·mean(G−R | N,S) + d̃·mean(G−R | E,W)]`, `d̃` = trung bình `d` của 4 lân cận. Cuối: `rgb = max(rgb, 0)`.
Halo cần: 2 (bước 1) + 2 (bước 3 `p+2δ`) + 2 (bước 5) + 2 (bước 6) = **8 px**.

### 3.3 HQ-Bayer (khe "amaze") — mặc định đề xuất: Menon, Andriani, Calvagno, "Demosaicing With Directional Filtering and a Posteriori Decision", IEEE TIP 16(1):132–141, 2007 (Q-P03-01)
1. Green theo H và V tại R/B bằng lọc 5-tap trên hàng/cột CFA `[−¼, ½, ½, ½, −¼]` (kiểu Hamilton–Adams).
2. Quyết định hậu nghiệm: `C_H = Σ_{5×5} |Δ_x (m − Ĝ_H)|`, `C_V = Σ_{5×5} |Δ_y (m − Ĝ_V)|` (gradient của chênh màu); chọn hướng có C nhỏ; nếu `|C_H − C_V| < τ·(C_H + C_V)` (τ = 0.1) thì trung bình (biến thể mềm của LiteRAW để giảm mosaic nhấp nháy).
3. R/B: nội suy chênh màu (R−G, B−G) song tuyến tính theo hướng đã chọn.
4. Tinh chỉnh (refining): cập nhật G bằng thành phần cao tần của R/B theo hướng chọn (lọc FIR 1D [1/3,1/3,1/3]), rồi cập nhật lại R/B.
5. Median chênh màu 3×3 (§3.5).
Halo: 2 (bước 1) + 2 (5×5) + 2 (bước 3) + 3 (refine) + 1 (median) = 10 → làm tròn **16** (dự phòng cho AMaZE nếu Legal duyệt). Oracle test: `colour-demosaicing` (BSD-3, Python, chỉ tooling) cho Menon 2007.
Nếu Legal duyệt AMaZE: đặc tả ý tưởng riêng `hq-amaze-idea.md` do người đọc khác viết; kernel thay thế trong cùng khe, cùng hợp đồng, impl_version khác.

### 3.4 Markesteijn (X-Trans 6×6) — ý tưởng: F. Markesteijn (2012, công bố qua dcraw 9.x/LibRaw); khung AHD: Hirakawa & Parks, "Adaptive Homogeneity-Directed Demosaicing", IEEE TIP 14(3), 2005
1. **Giới hạn green:** tại mỗi pixel không-green, `g_min/g_max` = min/max các green kề (4-lân cận và kề chéo trong khối 2×2 green của X-Trans).
2. **Giả thuyết green theo hướng:** M1: 4 hướng `{H, V, D1, D2}`; M3: 8 giả thuyết (4 hướng × 2 tập mẫu gần/xa). Mỗi giả thuyết `Ĝ_d = Σ w_k m(p + o_k)` + hiệu chỉnh bậc 2 từ mẫu cùng màu theo hướng (`½(2m(p) − m(p−s_d) − m(p+s_d))` với `s_d` khoảng tới mẫu cùng màu gần nhất theo hướng), rồi kẹp `[g_min, g_max]`. Bảng offset `o_k`, `s_d` cho 36 pha được **sinh lúc khởi tạo từ ma trận CFA** (`xtrans_tables(cfa)`), không hard-code theo hãng.
3. **R/B theo hướng:** chênh màu `R − Ĝ_d`, `B − Ĝ_d` nội suy từ mẫu R/B gần nhất trong vùng hỗ trợ của hướng d (khoảng cách ≤ 2).
4. **M3 lặp:** lượt 2 và 3 tính lại green tại R/B dùng chênh màu của lượt trước (green "đã sửa"), rồi bước 3 lại.
5. **Đồng nhất (homogeneity):** đổi mỗi giả thuyết sang không gian cảm nhận gần đúng `ℓ = cbrt(¼R + ½G + ¼B)`, `a = cbrt(R) − cbrt(G)`, `b = cbrt(B) − cbrt(G)` (camera-native, đủ cho xếp hạng); đạo hàm `D_d(p) = |∇ℓ|² + |∇a|² + |∇b|²` (sai phân trung tâm); `h_d(p) = #{q ∈ 3×3(p) : D_d(q) ≤ 8·min_e D_e(q)}`.
6. **Chọn:** `Hs_d = Σ_{5×5} h_d`; tập hướng `S = {d : Hs_d ≥ ⅞·max_e Hs_e}`; `rgb(p) = mean_{d∈S} rgb_d(p)`.
7. Median chênh màu 3×3 (§3.5) — giảm "maze/worm".
Halo: M1 **12**, M3 **24** px (02_PIPELINE §3.2).

### 3.5 False-color median (cố định, Q-P03-06)
`Δr = R − G`, `Δb = B − G`; `Δr' = median_{3×3}(Δr)`, `Δb' = median_{3×3}(Δb)`; `R = G + Δr'`, `B = G + Δb'`; chỉ áp HQ và M1/M3. Median 9 phần tử bằng mạng so sánh cố định (19 compare-swap) — xác định, không phân nhánh.

### 3.6 Half-size superpixel (REQ-P03-06)
- Bayer: khối 2×2 gốc chẵn → `(R, ½(G1+G2), B)`; kích thước `⌊W/2⌋×⌊H/2⌋`. Lệch pha ¼ px giữa kênh được chấp nhận (preview).
- X-Trans: chọn pha khối `(py,px) ∈ {0,1,2}²` sao cho mọi khối 3×3 có đúng 5G/2R/2B (kiểm ở khởi tạo); mỗi kênh = trung bình mẫu cùng màu trong khối → `⌊W/3⌋×⌊H/3⌋`.

### 3.7 Finalize (REQ-P03-02)
```
rgb_out[c] = rgb[c] / wb_ref[c]
clip_bits  = Σ_c 2^c · [ ∃ q ∈ 3×3(p): c(q)=c ∧ m(q) ≥ 0.995·wb_ref[c] ]      // đọc mosaic N01
A = f32(clip_bits)  // 0..7, chính xác trong f16
```
Giai đoạn **H** (khi `hl_reconstruct ≠ off`, Q-P03-05) chạy trước finalize, thuật toán & kernel thuộc SPEC-P05 (`hl_*.wgsl`), dùng `clip_bits`.

## 4. GPU — bố cục kernel WGSL
Quy ước: `@workgroup_size(16,16,1)` (256 invocation = giới hạn mặc định wgpu) cho kernel điểm/stencil; 8×8 cho kernel dùng `var<workgroup>` (giới hạn 16 KiB). Dispatch `ceil(w/16)×ceil(h/16)` trên **tile kể cả halo**. Một bind group/kernel: `@group(0)` = uniform `DemosaicParams` (binding 0) + input texture/storage + output storage texture. Không `shader-f16`. Chi tiết layout: `contracts/demosaic_uniforms.wgsl`.

| Kernel (file `shaders/demosaic/…`) | Entry | WG | In → Out | Pass |
|---|---|---|---|---|
| `n01_normalize.wgsl` | `normalize` | 16×16 | `R16Uint` → `r32float` (pad CFA trong tile) | 1 |
| `halfsize.wgsl` | `superpixel2`, `superpixel3` | 16×16 | `r32float` → `rgba16float` | 1 |
| `rcd.wgsl` | `rcd_vh`, `rcd_lpf`, `rcd_green`, `rcd_pq`, `rcd_rb_at_rb`, `rcd_rb_at_g` | 16×16 | `r32float` ×4 tạm → `rgba32float` tạm | 6 |
| `hq_menon.wgsl` | `hq_green_hv`, `hq_decide`, `hq_rb`, `hq_refine` | 16×16 / 8×8 (`hq_decide` dùng workgroup tile 12×12 cho tổng 5×5) | → `rgba32float` | 4 |
| `markesteijn.wgsl` | `mk_green_bounds`, `mk_green_dirs`, `mk_rb_dirs`, `mk_green_refine` (M3, ×2), `mk_deriv`, `mk_homog`, `mk_select` | 16×16 (`mk_homog` 8×8 shared 12×12×n_dir u8 → 1 152 B/dir) | 4/8 hướng `rgba16float` + `r16float` D_d + `r8uint` h_d | M1: 6, M3: 10 |
| `falsecolor.wgsl` | `median_chroma` | 8×8 (shared 10×10×2 f32 = 800 B) | `rgba32float` → `rgba32float` | 1 |
| `finalize.wgsl` | `finalize` | 16×16 | `rgba32float` + `r32float` (N01) → `rgba16float` (L0/ROI) | 1 |
| (P05) `hl_*.wgsl` | xem SPEC-P05 | | | 2–4 |

Mảng X-Trans offset (36 pha × tối đa 8 hướng × 6 offset) đặt trong **storage buffer read-only** `XtransTables` (≈ 7 KiB), sinh CPU một lần/ảnh.

### 4.1 Bộ nhớ theo tile (REQ-P03-11, -15)
`T = (tile + 2·H)²` px. Bayer tile 1024, H=16 (HQ) → T = 1 056² = 1 115 136 px. X-Trans tile 512, H=24 → T = 560² = 313 600 px.

| Thuật toán | Buffer tạm (B/px) | Tile | VRAM tạm/tile |
|---|---|---|---|
| N01 + RCD | m 4 + d 4 + L 4 + q 4 + rgb32 16 + out16 8 = 40 | 1024 (H=8: 1 040²) | ≈ 43 MB |
| N01 + HQ (Menon) | m 4 + G_H,G_V 8 + C 4 + rgb32 16 + tmp32 16 + out16 8 = 56 | 1024 (H=16) | ≈ 62 MB → **dùng tile 768 trên Tier B/C** (≈ 36 MB) |
| N01 + M1 | m 4 + 4×rgba16 32 + 4×D r16 8 + 4×h u8 4 + rgb32 16 + out 8 = 72 | 512 (H=12: 536²) | ≈ 21 MB |
| N01 + M3 | m 4 + 8×rgba16 64 + 8×D 16 + 8×h 8 + rgb32 16 + out 8 = 116 | 512 (H=24: 560²) | ≈ 36 MB |
| Half-size | m 4 + out 8/4 (½ cạnh) | toàn ảnh | 24MP: 96 + 48 MB (Bayer) |
Texture tạm lấy từ pool P11/IMP-GPU-002 (tái dùng giữa tile, double-buffer khi pipeline 3 giai đoạn). Ngân sách REQ-P02-13 tính cả tạm.

### 4.2 Tile planner
`TilePlan::new(W, H, tile, halo, period)` → danh sách `TileRect{core, padded, cfa_phase}`; `padded = core ± halo` cắt theo ảnh, phần thiếu pad CFA (§3.1); `cfa_phase = (padded.y0 mod P, padded.x0 mod P)` (= `Cfa::shifted`). Proptest: hợp các core = ảnh, không chồng; `padded ⊇ core ⊕ halo ∩ ảnh` (TC-UNIT-PIPE-004).

## 5. CPU reference
- Cùng công thức, cùng thứ tự cộng (tổng theo thứ tự stencil cố định, không `rayon::sum` không xác định), f32, `mul_add` **không dùng** (WGSL có thể/không fuse → so parity bằng ngưỡng, không bit-exact CPU↔GPU).
- Song song hóa theo hàng tile (rayon `par_chunks`), mỗi tile kiểm `CancellationToken`.
- Dùng cho: golden tham chiếu, parity, đường fallback CPU (REQ-P02-17, IMP-GPU-018), máy không có DX12 (Tier C/WARP chậm).

## 6. Cache key (bổ sung REQ-P02-12)
- N01: `node_id ‖ impl_version(N01) ‖ ctx(source fast_hash, decoder) ‖ roi ‖ level` — không tham số người dùng; thường **không cache** (class none, P02) vì rẻ.
- N04: `blake3(N04 ‖ impl_version(N04)=compose(algo) ‖ params_hash({demosaic, exposure.hl_reconstruct}) ‖ key(N02) ‖ roi ‖ level ‖ quality ‖ ctx ‖ ext)` với `ext = algo_resolved (u8) ‖ tile_size (u16) ‖ halo (u8) ‖ hl_mode (u8: off=0, clip=1, opposed=2) ‖ HighlightStage.impl_version (u32; 0 khi hl_mode=off — đổi thuật toán `opposed` không làm miss cache khi đang off; REQ-P02-35)`. `halo` = halo thuật toán + halo giai đoạn H (0 với off/clip, ≤ 8 với opposed). `tile_size` có trong key vì vùng lõi đã chứng minh bit-identical, nhưng ghép tile vs ROI có thể khác ≤ 1 ulp ở f16 → an toàn hơn khi key khác nhau.
- `impl_version(algo)`: RCD=1, HQ_MENON=1 (HQ_AMAZE=100+), MK1=1, MK3=1, HALFSIZE=1, FALSECOLOR=1, FINALIZE=1 → `impl_version(N04) = hash(các phần tử dùng)`.
- `level`: half-size ghi `level = 1` (Bayer) / `level = "1/3"` mã 0x13 (X-Trans) — P11 dùng để chọn nguồn dựng pyramid.

## 7. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | N01 công thức, pad giữ pha (proptest mọi pha 2/6), superpixel đếm màu, `resolve_algo` bảng, tile planner, X-Trans tables (36 pha) | TC-UNIT-DEMOS-001…006, TC-UNIT-PIPE-004 |
| Ground-truth | GT-24: ảnh RGB tuyến tính (raw.pixls.us CC0 demosaic tham chiếu rồi downsample ×4 → gần như không alias) → re-mosaic Bayer RGGB/BGGR + X-Trans (2 pha) → demosaic → CPSNR (bỏ viền 16 px) | TC-GOLD-DEMOS-001, -002 |
| Artefact | Chart tổng hợp `tools/golden-gen`: Siemens star, zone plate, cạnh nghiêng 5°, xám phẳng + nhiễu Poisson-Gauss (σ theo ISO 100/3200/12800) → false color, zipper, maze (FFT tại f = 1/6, 1/3 cyc/px) | TC-GOLD-DEMOS-003 |
| Golden hồi quy | G2 (30 RAW) recipe R00_neutral, cùng adapter-class | TC-GOLD-DEMOS-004 |
| Parity | CPU vs GPU qua MT-1 (SPEC-P04 §MT-1; camera → as-shot WB → ma trận → DRT → sRGB → Lab D50) | TC-INT-PIPE-001, -002, -016, -017 |
| Tile | tile vs toàn ảnh bit-identical lõi, seam ΔE ≤ 0.1 | TC-INT-PIPE-009, TC-UNIT-DEMOS-003 |
| Robust | NaN/Inf, determinism, OOM, hủy | TC-INT-PIPE-019, -012, -015, TC-UNIT-DEMOS-005 |
| Perf | criterion GPU (timestamp-query nếu `Features::TIMESTAMP_QUERY`, else CPU wall-clock quanh submit+done) Tier A/B/C; CPU ref | TC-PERF-DEMOS-001…004 |
| Oracle (báo cáo, không gate) | LibRaw AHD/X-Trans 3-pass (tools/libraw-oracle) — PSNR giữa hai thuật toán, theo dõi xu hướng | (báo cáo) |

Định nghĩa chỉ số (crate `literaw-testkit::demosaic_metrics`):
- `CPSNR = 10·log10(1 / MSE_rgb)` trên ảnh [0,1] (chuẩn hóa theo white của GT).
- `false_color = mean(|a*| + |b*|)` trên mask "xám có cạnh" (chart xám: a*=b*=0 lý tưởng), Lab qua MT-1.
- `zipper = tỉ lệ pixel cạnh có |Δ(R−G)| xen kẽ dấu theo chu kỳ 2 px > 0.02` (định nghĩa chi tiết trong testkit).
- `maze = E(f ∈ {1/6,1/3}) / E_noise` (phổ 2D kênh G−mean trên vùng phẳng 256², E_noise = trung bình năng lượng vành tần số lân cận).

## 8. Rollout
- S2: T-P03-01…09 (N01, half-size, RCD, tile, auto, CPU ref, golden) — mở khóa mở ảnh thật + P04/P05.
- S2–S3: T-P03-10…14 (Markesteijn M1/M3, HQ sau Q-P03-01, ROI, perf).
- Không feature flag; `demosaic.method` mặc định `auto`. Thay thuật toán sau phát hành → tăng `impl_version` (cache tự miss); sidecar không đổi.

## 9. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Legal không duyệt AMaZE / RCD clean-room | TB | HQ = Menon 2007 (bài báo); RCD có thể thay bằng Menon "nhanh" (không refine) nếu cần |
| M3 vượt 250 ms Tier B | TB | Giảm 8→6 giả thuyết; homogeneity 3×3 thay 5×5; M3 chỉ khi export |
| Sai số parity X-Trans ở cạnh (ngưỡng so sánh homogeneity) | Cao | So sánh `D_d ≤ 8·min` dùng f32 cùng thứ tự; mask cạnh khi đo p95 (spec cho phép) |
| Băng thông iGPU (Tier C) | TB | Tile 512, gộp `rcd_pq + rcd_rb_at_rb` khi có lợi; half-size cho interactive |
| Lệch pha CFA khi crop/tile | Cao | proptest `Cfa::shifted` (P01) + test tile bit-identical |

## 3. Contracts — ánh xạ template
Contracts nằm trong thư mục `contracts/` của spec này (xem spec.md §7 Dữ liệu & hợp đồng) và các mục kernel/cache key phía trên.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «7. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «8. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «9. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
