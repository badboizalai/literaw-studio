---
id: PLAN-P09
spec: SPEC-P09
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P09 Detail (N04N + N10D)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 4.1 Scene-linear | ✓ | N04N trên camera RGB tuyến tính; N10D áp hệ số nhân lên working tuyến tính (luma cảm nhận chỉ để tính hệ số) |
| 4.3 Preview ≈ export | ✓ | quy tắc pyramid REQ-P09-06/10; SSIM ≥ 0,98 |
| 4.4 Bất định | ✓ | không atomics float; reduction ước lượng nhiễu trên CPU theo thứ tự cố định |
| 9 Clean-room | ✓ | Starck & Murtagh (à trous, η_j), Foi et al. 2008 (mô hình Poisson-Gauss); không đọc darktable/RawTherapee |
| 10 Hiệu năng | ✓ | §5 spec; tách được; f16 lưu trung gian, f32 tính |
| 12.1 Lỗi thân thiện | ✓ | fallback AI → classic |

## 2. Thiết kế
### 2.1 Vị trí mã
- `crates/literaw-core/src/nodes/denoise/{mod.rs, atrous.rs, noise_model.rs}`; `crates/literaw-core/src/nodes/sharpen.rs`; đăng ký đồ thị trong `crates/literaw-core/src/graph/registry.rs`.
- `crates/literaw-gpu/shaders/detail/{denoise_atrous.wgsl, sharpen.wgsl}`; `crates/literaw-gpu/src/nodes/detail.rs`.

### 2.2 Luồng (theo CHG-005 / DEC-054)
```
N01 → N02 → N04 demosaic → [pyramid L] → N04N denoise(L) → N04R heal(L) → N05 WB → … → N10 → N10D sharpen(L) → N11 …
```
N04N cache class high (như P02); key gồm `NoiseModel` hash + `denoise.*` + L. Thuật toán demosaic (chọn `h`, CHG-0055) đã được phủ: `demosaic.method` nằm trong key N04 nối vào, quality và level nằm trong key mọi node.

### 2.3 Biến đổi đối lập (REQ-P09-01)
`O = [[1/√3, 1/√3, 1/√3], [1/√2, 0, −1/√2], [1/√6, −2/√6, 1/√6]]`, `O·Oᵀ = I`, nghịch = Oᵀ. `d_c` từ `ColorData::wb_as_shot` (từ `cam_mul` của P01, chuẩn hóa `d_G = 1`); thiếu hoặc ≤ 0 ⇒ 1.
Phương sai: `σ_Y² = (d_R²σ_R² + d_G²σ_G² + d_B²σ_B²)/3`; `σ_{C1}² = (d_R²σ_R² + d_B²σ_B²)/2`; `σ_{C2}² = (d_R²σ_R² + 4d_G²σ_G² + d_B²σ_B²)/6`, với `σ_c² = a_c·max(μ_c, 0) + b_c`, `μ_c` = kênh c của `c₂` (xấp xỉ trung bình cục bộ) chia `d_c`.

### 2.4 Ước lượng nhiễu (REQ-P09-03)
1. Ảnh nguồn: pyramid L1 của N04 **không dùng** (nhiễu bị trung bình hóa) → dùng L0 crop trung tâm 50 % × 50 %, bước lấy mẫu 2 (giảm chi phí, giữ thống kê nhiễu).
2. Mỗi kênh c: `w₁` (thang 1) và `μ = c₂`; loại pixel có kênh bất kỳ ≥ 0,95·white (clip) hoặc `μ < 0`.
3. 32 bin đều theo `√μ` với `μ ∈ [0; 0,95·white)` (CHG-0063, `bin = min(⌊32·√(μ / (0,95·white))⌋, 31)`); mỗi bin cần ≥ 500 mẫu. Với nhiễu Gauss, phân vị 25 % của |N(0, σ²)| là `0,3186·σ` (0,3186 = Φ⁻¹(0,625)); dùng phân vị thấp thay median để texture ít làm phồng ước lượng: `σ_bin = Q25(|w₁|)/(0,3186·η₁)`.
4. Hồi quy `σ_bin² = a_c·μ_bin + b_c`, bình phương tối thiểu có trọng số `n_bin`, ràng buộc a, b ≥ 0 (NNLS 2 biến: thử 4 trường hợp biên).
5. < 4 bin hợp lệ ⇒ `a_c = 0`, `b_c = (Q25 toàn cục/(0,3186 η₁))²`. Kết quả + `impl_version` lưu `NoiseModel` (schema).

### 2.5 Co hệ số (REQ-P09-04)
`shrink(w, T, r) = w − (1 − r)·clamp(w, −T, T)` — liên tục, |w| ≤ T ⇒ còn r·w; |w| > T ⇒ giảm (1−r)T (soft-threshold khi r = 0). Kênh Y: `T = k_Y g_j η_j σ_Y`; kênh C₁/C₂: `T = k_C h_j η_j σ_{C}` riêng từng kênh. Hằng số trong `DenoiseConsts` (tạm, S-P09-1). `h` chọn theo demosaic (CHG-0055): `DenoiseNode` giữ `CfaKind` của nguồn, gọi `resolve_algo` của N04 rồi truyền `Option<DemosaicAlgo>` vào `DenoiseResolved::from_params`; RCD dùng `H_CHROMA_RCD`, còn lại (kể cả RGB) dùng `H_CHROMA`.

### 2.6 Theo pyramid (REQ-P09-06)
Level L: `σ_L = σ_{L0}/2^L` (giả định nhiễu trắng, downsample trung bình 2×2 giảm std ×½ mỗi mức — SPEC-P11 dựng pyramid L1–L4 sau N04 bằng box filter 2×2 trong linear theo Q-P03-12/`REQ-P11-01`; nếu bộ lọc đổi, hệ số đo bằng test và lưu `DenoiseConsts::LEVEL_NOISE_FACTOR`). Thang `j` tại L tương ứng `j + L` tại L0: dùng `g_{j+L}, h_{j+L}` (chỉ số > 4 với `g`, > 6 với `h` ⇒ 0, tức không co) và `η_j` (η thuộc về thang tại mức đang xử lý). Số thang thực hiện tại L: `J_L = max(1, 4 − L)` cho Y, `max(1, 6 − L)` cho C₁, C₂.

### 2.7 Làm nét (REQ-P09-07…10)
- `Ψ(x) = perceptual_luma(x)` (P06 T-P06-02): `Y = 0,2627R + 0,6780G + 0,0593B` → T DRT v1 → OETF sRGB. `Ψ⁻¹` trên vô hướng: `Transfer::Srgb.decode` (P04 `literaw-color::transfer`) → `DrtV1::t_inv` (P05) → Y.
- Gauss rời rạc: nhân chuẩn hóa, bán kính `⌈3σ⌉`, biên mirror. `G₁` cho masking: σ = 1 (bán kính 3, + Sobel 1 = 4 px tính song song `G_σ` ⇒ halo N10D = `max(⌈3σ⌉, 4)` khi `mask > 0`, `⌈3σ⌉` khi `mask = 0`).
- Sobel: `e = √(Gx² + Gy²)/8`.
- Áp: `g = clamp(Ψ⁻¹(P')/Ψ⁻¹(P), 0,25, 4)`, `x' = g·x` (giữ sắc độ). Thứ tự: N10 xong → N10D → N11.
- Level L: `σ_L = σ/2^L`; `σ_L < 0,5` ⇒ skipped (khóa cache có L).

### 2.8 Giao diện AI (REQ-P09-12)
`trait DenoiseBackend { fn run(&self, …) }` — classic (P09) và ai (M-spec). Thiếu model ⇒ chạy classic và trả cờ fallback có kiểu để `literaw-app` phát `dev://degraded{reason:"ai_unavailable"}` một lần/session (Q-P09-06; cần CHG nhỏ bổ sung `DegradeReason::AiUnavailable` vào `SPEC-F04`). Chưa định nghĩa vị trí AI trong pipeline (M-spec quyết định, có thể trên CFA).

### 2.9 GPU
- à trous: 1 pass ngang + 1 pass dọc mỗi thang (tách được, dilation), 6 thang → 12 dispatch + 1 pass reconstruct/shrink gộp (lưu w_j f16 — kiểm tra sai số ≤ golden; nếu vượt, f32). Thang 5–6 (dilation 16, 32) đọc thẳng storage buffer vì shared memory cần 36 KiB, vượt 16 KiB mặc định của WebGPU (CHG-0055).
- Sharpen: Gauss tách được 2 pass + 1 pass áp (Sobel + mask + gain).
- Workgroup 16×16, shared memory tile có halo.

### 2.10 Cache key
N04N: `(input key, NoiseModel hash, luma, luma_detail, chroma, mode, L, impl "dn-v1.3")`. N10D: `(input key, amount, radius, detail, mask, L, impl "sh-v1.0")`.

## 3. Contracts
`contracts/detail_types.rs`, `contracts/detail_uniforms.wgsl`, `contracts/noise_model.schema.json`.

## 4. Chiến lược kiểm thử
- Unit: identity/orthonormal (TC-UNIT-DET-001), ước lượng nhiễu (TC-UNIT-DET-002), sharpen halo/mask (TC-UNIT-DET-003), mặc định (TC-UNIT-DET-004), layout (TC-UNIT-DET-005).
- SYN-NOISE: tạo bằng script dev (ảnh sạch = render tổng hợp + ảnh G2 ISO 100 giảm 4× làm "sạch"), nhiễu Poisson-Gauss tham số công bố (ước lượng từ khung tối/phẳng tự chụp).
- Golden: TC-GOLD-DET-001 (định lượng PSNR/chroma), TC-GOLD-DET-002 (R09 hồi quy).
- Tích hợp: TC-INT-DET-001 (preview vs export), TC-INT-DET-002 (AI fallback), TC-INT-PIPE-005/009/019.
- Perf: TC-PERF-DET-001.

## 5. Rollout
- CHG-005 đã áp: N04N và N10D đã có khung đăng ký trong `crates/literaw-core/src/graph/registry.rs` (T-P02-22; T-P09-08 mở khoá để gắn executor thật); nguồn RGB (không RAW) chạy N04N trên ảnh đã nạp (REQ-P02-39).
- Hằng số tạm khóa sau spike S-P09-1 (`T-P09-12`, Q-P09-05); đổi hằng số ⇒ tăng `impl_version`.
- CHG theo dõi: bổ sung `DegradeReason::AiUnavailable` vào `SPEC-F04` (Q-P09-06) và kiểm tra `halo_sharpen` ở `SPEC-P02` khi `mask > 0 ∧ radius < 4/3`.

## 6. Rủi ro & spike
- S-P09-1 (Opus, 1 ngày): chốt k_Y, k_C, g, h, r, τ, t trên G2 (ISO 100–12800), G3 (da), G4 (lá cây); xác nhận LEVEL_NOISE_FACTOR.
- Rủi ro: chroma blotch thô hơn 126 px ở ISO 12800 không bị co (CHG-0055 đã thêm thang 5–6); `h` lớn làm mất chi tiết màu nhạt, số đo ở CHG-0055.
- Rủi ro: hệ số g làm nét gây ám màu khi một kênh gần 0 — g nhân đều 3 kênh nên không đổi tỉ lệ; kẹp [¼, 4].
