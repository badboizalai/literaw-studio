---
id: SPEC-P09
title: Detail — giảm nhiễu cổ điển (wavelet à trous, mô hình nhiễu ước lượng từ ảnh) + làm nét capture/creative (USM trên luma cảm nhận, Detail, Masking)
status: Approved
version: 0.3
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C)
refs:
  fr: [FR-050, FR-051, FR-052]
  us: [US-025]
  nfr: [NFR-004, NFR-034, NFR-038, NFR-039]
  br: [BR-003, BR-034]
  adr: [ADR-005]
  dec: [DEC-019, DEC-020, DEC-023, DEC-054, DEC-055, DEC-152]
  imp: [IMP-GPU-011, IMP-GPU-008]
  depends: ["SPEC-P02 v0.5 (params denoise.*, sharpen.*; N04N, N10D; CHG-005)", "SPEC-P03 (N04 demosaic)", "SPEC-P11 (pyramid L1–L4 box 2×2 sau N04, DEC-152)", "SPEC-P05 (DRT v1, N10)", "SPEC-P06 (curvespace, perceptual_luma)", "SPEC-P01 (metadata: ColorData::wb_as_shot, ISO)", "SPEC-F04 (dev://degraded)"]
---
# SPEC-P09 — Detail: giảm nhiễu cổ điển (N04N) + làm nét (N10D)

> Thuật ngữ: Concept Clarity §2. Node theo SPEC-P02: **N04N Denoise (cổ điển)** (`denoise.*`, sau N04, trước N05; halo 126 px @L0, cache high theo tầng pyramid; mã N03 để trống, DEC-054) và **N10D Detail sharpen** (`sharpen.*`, vị trí chính thức sau N10, trước N11 — DEC-055). **DEC-020**: làm nét capture + creative thuộc P09; output sharpening (N19) thuộc P12. Vị trí N10D (sau N10, trước N11) và N04N (sau N04, trước N05) đã chốt theo DEC-054/DEC-055 (CHG-005). AI denoise (`denoise.mode = ai`, FR-052, v1) chỉ được định nghĩa giao diện ở đây; thuật toán thuộc spec AI (M-spec). Clean-room: biến đổi wavelet à trous (Starck, Murtagh & Bijaoui 1998; Starck & Murtagh 2002), ước lượng nhiễu Poisson-Gauss (Foi et al. 2008, ý tưởng hồi quy theo mức tín hiệu), unsharp mask (tài liệu xử lý ảnh công khai). Không đọc mã darktable/RawTherapee (GPL).

## 1. Bối cảnh & mục tiêu
Ảnh ISO cao (đám cưới, sự kiện trong nhà, đêm phố — persona VN/CN) cần giảm nhiễu màu triệt để và nhiễu sáng có kiểm soát, và mọi ảnh RAW cần làm nét capture mặc định (US-025). Mục tiêu:
1. NR cổ điển: ISO 6400 hết nhiễu màu, PSNR +≥ 3 dB (FR-051), không đổi màu trung bình, không tạo vệt "bệt".
2. Làm nét không halo tại Amount 60/Radius 1,0; Masking ẩn vùng phẳng (FR-050).
3. Preview ≈ export (BR-034, NFR-039) dù preview chạy ở mức pyramid thấp.
4. Ngân sách: N04N ≤ 30 ms Tier B (IMP-GPU-011) cho tile/preview tương ứng; slider p95 theo DEC-023.

## 2. Phạm vi
- Trong phạm vi:
  - `literaw-core::nodes::denoise` (N04N classic CPU) + WGSL `detail/denoise_atrous.wgsl`; ước lượng mô hình nhiễu `NoiseModel` (cache theo ảnh).
  - `literaw-core::nodes::sharpen` (N10D CPU) + WGSL `detail/sharpen.wgsl`.
  - Hành vi theo pyramid level (preview) và tile (export, halo).
  - Giao diện `mode = ai`: fallback classic + `dev://degraded{reason:"ai_unavailable"}` khi chưa có model.
- **Ngoài phạm vi (Out of scope):**
  - AI denoise (FR-052, US-026 — v1, M-spec), super resolution (FR-053).
  - Output sharpening khi export (N19, P12), làm nét theo mask cục bộ (M01 dùng lại kernel ở đây).
  - Deconvolution (Richardson–Lucy) cho capture sharpening — hoãn v1.x+ (Q-P09-04 đã chốt: 1.0 dùng USM mặc định theo REQ-P09-11).
  - NLM/BM3D (01_OSS: fallback "tự viết") — không làm ở 1.0; wavelet đủ cho FR-051 nếu đạt AC.
  - Defringe/khử viền tím (P10 Q).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P09-01 | Ubiquitous | N04N classic SHALL xử lý ảnh **camera RGB sau demosaic, trước WB người dùng** (DEC-054): chuẩn hóa `u_c = x_c·d_c` với `d_c` = hệ số WB máy (`ColorData::wb_as_shot` từ `cam_mul` của P01, chuẩn hóa d_G = 1; thiếu hoặc ≤ 0 ⇒ 1), biến đổi đối lập trực chuẩn `Y = (u_R + u_G + u_B)/√3`, `C₁ = (u_R − u_B)/√2`, `C₂ = (u_R − 2u_G + u_B)/√6`, khử nhiễu, biến đổi ngược và chia `d_c`. | FR-051, 03_COLOR (camera space), plan §2.3 |
| REQ-P09-02 | Ubiquitous | Phân rã SHALL là wavelet à trous nhân B3-spline `h = [1, 4, 6, 4, 1]/16` (tách được), J = 4 thang cho Y và J = 6 thang cho C₁, C₂ (CHG-0055), giãn `2^(j−1)`, biên phản xạ (mirror, không lặp mép); hệ số chi tiết `w_j = c_{j−1} − c_j`; tái tạo `c_J + Σ w'_j`; với `w' = w` (tham số 0) kết quả SHALL bằng đầu vào (≤ 1e-6 tương đối). Bán kính hỗ trợ tổng = 126 px = halo N04N (P02, CHG-0058). | IMP-GPU-011, P02 halo |
| REQ-P09-03 | Ubiquitous | Mô hình nhiễu SHALL là Poisson-Gauss từng kênh `σ_c²(μ) = a_c·μ + b_c` (đơn vị chuẩn hóa sau N01), ước lượng **từ ảnh** (plan §2.4): trong 32 bin đều theo `√μ` với `μ = c₂` trên `[0; 0,95·white)` (CHG-0063; crop trung tâm 50 %, bỏ pixel clip) lấy `σ_bin = Q25(|w₁|)/(0,3186·η₁)` (phân vị 25 % thay median để giảm ảnh hưởng texture), hồi quy tuyến tính có trọng số trên ≥ 4 bin hợp lệ (mỗi bin ≥ 500 mẫu); a_c, b_c ≥ 0; thất bại ⇒ `a_c = 0`, `b_c = (Q25 toàn cục/(0,3186·η₁))²`. Mô hình SHALL được cache theo `(source hash, impl_version)`. | FR-051, IMP-GPU-011 |
| REQ-P09-04 | Ubiquitous | Ngưỡng tại thang j SHALL là `T_j^Y = k_Y·g_j·η_j·σ_Y(μ)`, `T_j^C = k_C·h_j·η_j·σ_C(μ)` với `σ_Y² = Σ d_c² σ_c²/3`, `σ_C²` tương ứng theo hệ số của C₁, C₂, η = (0,889; 0,200; 0,086; 0,041; 0,0204; 0,0102) (độ lệch chuẩn nhiễu trắng đơn vị qua à trous B3 2D), `k_Y = 3·luma/100`, `k_C = 5·chroma/100`, `g = (1,0; 0,8; 0,5; 0,25)`, `h = (1,0; 2,0; 3,0; 3,0; 3,0; 3,0)` khi N04 dùng RCD và `h = (1,0; 1,5; 2,0; 2,5; 2,5; 2,5)` với HQ, Markesteijn và nguồn RGB (CHG-0055; thuật toán suy từ `demosaic.method`, CFA, quality và level như N04); co hệ số `w' = w − (1 − r)·clamp(w, −T, T)` với luma `r = 0,5·luma_detail/100`, chroma `r = 0`. luma = 0 ⇒ Y không đổi; chroma = 0 ⇒ C không đổi; cả hai 0 ⇒ N04N skipped. | FR-051, plan §2.5 |
| REQ-P09-05 | Ubiquitous | Trên SYN-NOISE (ảnh sạch tổng hợp + nhiễu Poisson-Gauss mô phỏng ISO 6400, a, b đo từ khung tối/phẳng công khai), với luma 50, chroma 50: PSNR SHALL tăng ≥ 3 dB; độ lệch chuẩn C₁, C₂ trên patch phẳng giảm ≥ 90 %; trung bình patch đổi ≤ 0,5 % (không ám màu); ước lượng σ trong ±15 % so giá trị mô phỏng. | FR-051, US-025 |
| REQ-P09-06 | State | WHILE render preview ở pyramid level L ≥ 1, N04N SHALL xử lý mức L với mô hình nhiễu `σ_L = σ/2^L` và thang tương ứng `j + L` của L0 (thang > 4 của Y và > 6 của C₁, C₂ bỏ, `g_{j+L}`, `h_{j+L}`, `η_j` theo mức); ảnh preview (L1, L2) SHALL SSIM ≥ 0,98 so export L0 cùng tham số thu về kích thước preview (box 2×2 tuyến tính) (CHG-0043). | BR-034, NFR-039, P02 pyramid |
| REQ-P09-07 | Ubiquitous | N10D SHALL làm nét trên luma cảm nhận `P = perceptual_luma(x)` (P06 — Y Rec.2020 qua T của DRT v1 và OETF sRGB): `D = P − G_σ*P` (Gauss tách được, σ = `radius` px @L0, bán kính 3σ), `D' = D/√(1 + (D/τ)²)` với `τ = 0,005 + 0,045·(detail/100)²`, `P' = P + k·m·D'`, `k = 1,5·amount/100`; áp lên working bằng hệ số `g = clamp(Ψ⁻¹(P')/Ψ⁻¹(P), 2⁻², 2²)`, `x' = g·x` (Ψ⁻¹ = nghịch đảo luma cảm nhận, P06); `Ψ⁻¹(P) ≤ 1e-6` ⇒ g = 1. amount = 0 ⇒ skipped. | FR-050, DEC-020, plan §2.7 |
| REQ-P09-08 | Ubiquitous | Masking SHALL: `e = |∇(G₁*P)|` (Sobel/8), `t = 0,004 + 0,056·(mask/100)²`, `μ = min(1, mask/5)`, `m = 1 − μ·(1 − ss(0,5t, 1,5t, e))`; mask = 0 ⇒ m ≡ 1; mask = 100 ⇒ vùng phẳng (e < 0,5t) không được làm nét. | FR-050 |
| REQ-P09-09 | Ubiquitous | Trên cạnh bước tổng hợp (0,1 → 0,4 tuyến tính, mờ Gauss σ = 1 px) với amount 60, radius 1,0, detail 25, mask 0: overshoot SHALL ≤ 3 ΔL* và độ rộng vùng overshoot ≤ 3 px mỗi bên; acutance (gradient cực đại) tăng ≥ 25 %. | FR-050 ("không halo tại Amount 60/Radius 1.0"), Q-P09-03 |
| REQ-P09-10 | State | WHILE preview ở level L với `σ/2^L < 0,5`, N10D SHALL bỏ qua (không áp làm nét trên ảnh thu nhỏ) và UI SHALL hiện gợi ý `edit.detail.zoom_hint` ("xem 100 % để đánh giá"); ở L với `σ/2^L ≥ 0,5` dùng `σ_L = σ/2^L`. | BR-034, 06 §1 |
| REQ-P09-11 | Ubiquitous | Với ảnh RAW, mặc định `sharpen.{amount 40, radius 1,0, detail 25, mask 0}` SHALL đóng vai **capture sharpening** (DEC-020) và N10D SHALL chạy; với ảnh non-RAW, mặc định SHALL là `sharpen.amount = 0`, `denoise.chroma = 0` (`default_rgb`, P02). | DEC-020, P02 schema |
| REQ-P09-12 | Event | WHEN `denoise.mode = ai` và model AI chưa có/không chạy được, N04N SHALL chạy classic với cùng `luma/chroma`, phát `dev://degraded{reason:"ai_unavailable"}` một lần/session (bổ sung `DegradeReason::AiUnavailable` vào SPEC-F04 qua CHG theo dõi — Q-P09-06); khi AI có (M-spec), N04N SHALL ủy quyền cho M-spec với `ai_strength`. | FR-052, Hiến chương 12.1 |
| REQ-P09-13 | Ubiquitous | Export tile SHALL đọc halo ≥ 126 px (N04N, khớp `SPEC-P02` `registry.rs`) và ≥ `max(⌈3σ⌉, 4)` px khi `mask > 0` hoặc `⌈3σ⌉` px khi `mask = 0` (N10D — `G₁` bán kính 3 + Sobel 1 = 4 px tính song song `G_σ`); tile vs full-frame ΔE00 max ≤ 0,1 (không seam); ước lượng nhiễu SHALL dùng mô hình đã cache (không ước lượng theo tile). | TC-INT-PIPE-009, NFR-034 |
| REQ-P09-14 | Ubiquitous | CPU tham chiếu SHALL tồn tại cho N04N, N10D; GPU vs CPU (MT-1) ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter); golden R09 mean ≤ 0,10, p95 ≤ 0,3, SSIM ≥ 0,995; bất định giữa lần chạy (NFR-034). | TC-INT-PIPE-005, NFR-034, 04_GOLDEN |
| REQ-P09-15 | Unwanted | IF đầu vào có NaN/±Inf THEN coi = 0; giá trị âm (sau trừ đen) SHALL được xử lý như số thực (không kẹp) trong N04N, μ dùng `max(μ, 0)` khi tính σ; đầu ra SHALL hữu hạn. | TC-INT-PIPE-019 |
| REQ-P09-16 | State | WHILE kéo slider `denoise.*`/`sharpen.*`, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C); N04N @L0 24MP SHALL ≤ 12/30/90 ms, @L2 ≤ 1/3/9 ms; N10D @L0 ≤ 4/10/30 ms. | DEC-023, NFR-004, IMP-GPU-011 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P09-01** (REQ-P09-01, 02) — Given ảnh ngẫu nhiên 512² camera RGB (có giá trị âm) và d_c bất kỳ, When N04N với tham số 0 hoặc co bằng 0, Then đầu ra = đầu vào ≤ 1e-6 tương đối; biến đổi đối lập trực chuẩn (ma trận × chuyển vị = I ≤ 1e-7).
  - Kiểm chứng: TC-UNIT-DET-001
- **AC-P09-02** (REQ-P09-03) — Given SYN-NOISE với (a, b) đã biết ở 5 mức ISO và ảnh G2 ISO 100/3200/6400/12800, When ước lượng, Then σ(μ) lệch ≤ 15 % (tổng hợp) tại 5 mức μ; ảnh thật cho σ tăng đơn điệu theo ISO; ảnh phẳng toàn phần/clip toàn phần ⇒ fallback không lỗi.
  - Kiểm chứng: TC-UNIT-DET-002
- **AC-P09-03** (REQ-P09-04, 05) — Given SYN-NOISE ISO 6400, When luma 50 chroma 50, Then PSNR +≥ 3 dB; std C₁,C₂ trên patch phẳng −≥ 90 %, kể cả khi nhiễu đi qua mosaic + demosaic RCD, HQ, Markesteijn-1/-3 (CHG-0055); trung bình patch đổi ≤ 0,5 %; luma 0 ⇒ Y bit-identical với đầu vào; chroma 0 ⇒ C₁, C₂ không đổi.
  - Kiểm chứng: TC-GOLD-DET-001
- **AC-P09-04** (REQ-P09-06, 10) — Given 10 ảnh G2 ISO cao, When preview L1/L2 vs export L0 (export thu về kích thước preview, box 2×2 tuyến tính; CHG-0043), Then SSIM ≥ 0,98; N10D bị bỏ khi σ/2^L < 0,5 và gợi ý zoom hiển thị.
  - Kiểm chứng: TC-INT-DET-001
- **AC-P09-05** (REQ-P09-07, 08, 09) — Given cạnh bước tổng hợp + vùng phẳng có nhiễu, When amount 60 radius 1,0 detail 25 mask 0/100, Then overshoot ≤ 3 ΔL*, rộng ≤ 3 px, acutance +≥ 25 %; mask 100 ⇒ std vùng phẳng không tăng (≤ +2 %); mask 0 ⇒ m ≡ 1; g ∈ [¼, 4].
  - Kiểm chứng: TC-UNIT-DET-003
- **AC-P09-06** (REQ-P09-11) — Given RAW và JPEG mới mở, When đọc params mặc định, Then RAW: sharpen 40/1,0/25/0, chroma 25; JPEG: amount 0, chroma 0; RAW mặc định N10D chạy (không skipped).
  - Kiểm chứng: TC-UNIT-DET-004
- **AC-P09-07** (REQ-P09-12) — Given `mode = ai` không có model, When render, Then kết quả = classic cùng tham số (bit-identical) và đúng 1 event `ai_unavailable`.
  - Kiểm chứng: TC-INT-DET-002
- **AC-P09-08** (REQ-P09-13, 14, 15) — Given ảnh 61MP tổng hợp + 10 G2, When export tile vs full, GPU (dgpu/igpu/software) vs CPU, Then tile ΔE00 max ≤ 0,1; MT-1 đạt; golden R09 đạt; NaN/Inf đầu vào ⇒ 0 NaN đầu ra; 2 lần chạy bit-identical.
  - Kiểm chứng: TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-019, TC-GOLD-DET-002
- **AC-P09-09** (REQ-P09-16) — Given Tier A/B/C, When đo N04N/N10D @L0/@L2 và kéo slider 60 Hz 5 s, Then ≤ ngân sách §5; hồi quy > 10 % chặn merge.
  - Kiểm chứng: TC-PERF-DET-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu (A / B / C) | Cách đo | TC |
|---|---|---|---|
| N04N classic @L0 24MP | ≤ 12 / 30 / 90 ms | criterion GPU | TC-PERF-DET-001 |
| N04N @L2 | ≤ 1 / 3 / 9 ms | criterion | TC-PERF-DET-001 |
| Ước lượng nhiễu (1 lần/ảnh, nền) | ≤ 40 ms CPU (crop 50 % L0, bước 2) | criterion | TC-PERF-DET-001 |
| N10D @L0 24MP · @L1 | ≤ 4 / 10 / 30 ms · ≤ 1 / 3 / 8 ms | criterion | TC-PERF-DET-001 |
| Kéo slider → frame | p95 ≤ 16 / 33 / 60 ms | e2e | TC-PERF-DET-001 |
| VRAM N04N | ≤ 4 buffer f16x4 mức đang xử lý (24MP @L0 ≈ 770 MB → tile 2048² bắt buộc ở Tier C) | wgpu counter | TC-PERF-DET-001 |
| Chất lượng | PSNR +≥ 3 dB; chroma std −≥ 90 %; halo ≤ 3 ΔL* | golden | TC-GOLD-DET-001, TC-UNIT-DET-003 |

## 6. UX, i18n, tooltip, hướng dẫn
- Key có sẵn: `edit.detail.{sharp_amount, sharp_radius, sharp_detail, sharp_masking, denoise_luma, denoise_color, ai_denoise}`.
- Key mới (đề xuất; hai key đầu đã nằm trong danh sách chờ của P02 §3): `edit.detail.denoise_luma_detail`, `edit.detail.ai_denoise_strength`, `edit.detail.zoom_hint`, `edit.detail.mask_preview` (giữ Alt khi kéo Masking để xem mặt nạ trắng/đen).
- Tooltip đề xuất (vi, ≤ 80 ký tự, DEC-010): `edit.detail.denoise_color` "Xóa đốm màu do ISO cao. 25 là mức an toàn cho hầu hết ảnh RAW."; `edit.detail.sharp_masking` "Tăng để chỉ làm nét cạnh, bỏ qua da và bầu trời. Giữ Alt để xem."
- Hành vi: `edit.detail.ai_denoise` hiển thị dạng **toggle "Khử nhiễu AI"** (tắt = `classic`, bật = `ai`, hiện slider `denoise.ai_strength` khi bật; khóa kèm `disabledReasonKey` theo `REQ-U03-28` khi thiếu model — Q-P09-07); giữ Alt khi kéo Masking hiển thị `m` (đen = không làm nét) trong viewport; xem trước Detail ở mức 100 % qua nút "Xem 100 %" (`edit.detail.view_100` của U03; loupe 1:1 nhúng hoãn v1.x).
- Guide: `03-chinh-sua-co-ban#chi-tiet-quang-hoc` (khớp `locales/vi.json` và `locales/en.json`).

## 7. Dữ liệu & hợp đồng
- `contracts/detail_types.rs` — `DenoiseConsts`, `SharpenConsts`, `NoiseModel`, `DenoiseResolved`, `SharpenResolved`, struct GPU.
- `contracts/detail_uniforms.wgsl` — `DenoiseParams` (112 B), `SharpenParams` (32 B), hàm `atrous_step`, `shrink`, `sharpen_apply`.
- `contracts/noise_model.schema.json` — `NoiseModel` (cache đĩa cạnh preview cache, U02).
- **Không thêm trường `DevelopParams`.** N04N phụ thuộc metadata `ColorData::wb_as_shot` (từ `cam_mul`, P01) — thuộc `ctx.source`, không thuộc params.

## 8. Rủi ro & phụ thuộc
- N04N đứng sau N04 (DEC-054, CHG-005) và sau pyramid L1–L4 (DEC-152) đã được áp vào P02 (thứ tự topo, cache class) và P03 (REQ-P03-06 từng coi NR là thượng nguồn demosaic). Lợi ích: kéo NR không phải demosaic lại và không dựng lại pyramid; ảnh non-RAW (G6) dùng cùng thuật toán. Nếu không chấp nhận, phương án B: à trous trên 4 mặt phẳng CFA đóng gói (Bayer) — X-Trans không hỗ trợ.
- Ước lượng nhiễu sai trên ảnh nhiều texture (lá cây) → phân vị 25 % + crop; vẫn có thể ước quá cao → bệt. Golden G4 phong cảnh canh.
- VRAM tier C: 24MP L0 không vừa — buộc tile (P11).
- Đồng bộ CHG theo dõi với spec đã Approved: (1) `SPEC-F04` (`events.md` & `crates/literaw-app/src/ipc/events.rs`) hiện có `DegradeReason::{GpuLost, CpuFallback, LowMemory, GpuSwitch}` — cần CHG nhỏ bổ sung `AiUnavailable` trước khi nối phát event IPC ở T-P09-04; (2) `SPEC-P02` (`crates/literaw-core/src/graph/registry.rs::halo_sharpen`) hiện trả `⌈3σ⌉` — cần CHG nhỏ bổ sung `max(⌈3σ⌉, 4)` khi `mask > 0 ∧ radius < 4/3` ở T-P09-08.
- Phụ thuộc: P06 `perceptual_luma` (T-P06-02), P05 `DrtV1` (`t_inv`, T-P05-03), P04 `Transfer::Srgb`, P03 N04 demosaic, P11 pyramid L1–L4 (box 2×2 tuyến tính, Q-P03-12), P01 `ColorData::wb_as_shot`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P09-01 — Đã đóng bởi CHG-005 / DEC-054 (N04N sau N04, camera RGB, trước WB, theo pyramid level; halo 30).
- [x] Q-P09-02 — Đã đóng bởi CHG-005 / DEC-055 (N10D chính thức sau N10, trước N11; bỏ nhãn "tạm").
- [x] Q-P09-03 — Ngưỡng "không halo" FR-050 chưa định lượng; spec đề xuất overshoot ≤ 3 ΔL*, rộng ≤ 3 px trên cạnh chuẩn. QA/Imaging xác nhận. — QA — S3 → **Chốt 2026-12-19 (CHG-0018):** Giữ ngưỡng spec đề xuất (`overshoot ≤ 3 ΔL*`, độ rộng `≤ 3 px` mỗi bên trên cạnh bước chuẩn 0,1→0,4 mờ σ = 1 px tại amount 60/radius 1,0/detail 25/mask 0; acutance +≥ 25 % — nhất quán ngưỡng ΔL* ≤ 3 của Q-P05-15). QA/Imaging xác nhận ảnh test cạnh chuẩn ở `verification.md` (T-P09-05/T-P09-11).
- [x] Q-P09-04 — Capture sharpening = USM mặc định (DEC-020 không nói thuật toán). Có cần deconvolution RL (PSF Gauss theo lens/aperture) cho 1.0? — Imaging + PO — S4 → **Chốt 2026-12-19 (CHG-0018):** Không làm deconvolution Richardson–Lucy ở 1.0 (hoãn v1.x+); capture sharpening 1.0 dùng USM mặc định trên luma cảm nhận (`amount 40, radius 1,0, detail 25, mask 0`, REQ-P09-11, DEC-020) để không phát sinh CSDL PSF theo ống kính/khẩu độ và giữ ngân sách GPU §5.
- [x] Q-P09-05 — Hằng số k_Y = 3, k_C = 4, g, r_detail, τ, t là **tạm** — spike S-P09-1 trên G2/G3 chốt. Da chân dung (G3) cần mức luma mặc định khác 0? — Imaging — S3 → **Chốt 2026-12-19 (CHG-0018):** Giữ bộ hằng trong `DenoiseConsts`/`SharpenConsts` là giá trị tạm v1.0, chốt và đóng băng qua spike S-P09-1 (`T-P09-12`, ghi vào `verification.md` §3; đổi hằng ⇒ tăng `DENOISE_IMPL`/`SHARPEN_IMPL`). Mặc định `denoise.luma = 0` cho mọi ảnh kể cả chân dung G3 (nhất quán `SPEC-P02` `params.schema.json` đã Approved và Hiến chương 7.1 giữ kết cấu da tự nhiên; chỉ `denoise.chroma = 25` cho RAW).
- [x] Q-P09-06 — Báo AI không khả dụng qua `dev://degraded{reason:"ai_unavailable"}` (cùng câu hỏi Q-P08-04). — Tech Lead — S3 → **Chốt 2026-12-19 (CHG-0018):** Dùng `dev://degraded{reason:"ai_unavailable"}` (không tạo namespace mới, nhất quán DEC-028/030/068, khớp payload `{sessionId, reason}` của `DevDegraded`). `literaw-core` báo cờ fallback có kiểu; mở CHG nhỏ bổ sung `DegradeReason::AiUnavailable` vào `SPEC-F04` (`events.md` + `crates/literaw-app/src/ipc/events.rs`) trước khi nối emit IPC ở T-P09-04.
- [x] Q-P09-07 — `edit.detail.ai_denoise` đang gán cho `denoise.mode` (enum) — UI là toggle "AI" hay segmented classic/AI? — UX — S4 → **Chốt 2026-12-19 (CHG-0018):** Hiển thị dạng **toggle "Khử nhiễu AI"** gắn key `edit.detail.ai_denoise` (tắt = `classic`, bật = `ai`, hiện slider `denoise.ai_strength` khi bật; khóa kèm `disabledReasonKey` theo `REQ-U03-28` khi thiếu model — khớp nhãn `locales/vi.json` và không cần thêm key enum phụ).
