---
id: SPEC-P07
title: HSL / Color mixer 8 dải (OkLCh, trọng số cos² phân hoạch đơn vị) + Vibrance/Saturation (lắp từ P05) + Color grading 3-way + Global, Blending, Balance (N11, N12)
status: Approved
version: 0.3
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C) · UX/Content (C) · Trend Curator (C — giá trị preset)
refs:
  fr: [FR-038, FR-039, FR-042, FR-043, FR-044, FR-025, FR-119]
  us: [US-034, US-037, US-039]
  nfr: [NFR-004, NFR-034, NFR-038, NFR-039]
  br: [BR-003, BR-007, BR-013]
  adr: [ADR-005]
  dec: [DEC-019, DEC-023, DEC-037, DEC-058, DEC-059, DEC-092]
  imp: [IMP-GPU-008, IMP-UI-008]
  depends: ["SPEC-P02 (params hsl.*, grading.*, vibrance, saturation; N11/N12)", "SPEC-P04 (Oklab/OkLCh Rec.2020; MT-1; Mega-Pass)", "SPEC-P05 (toán vibrance/saturation + vibsat.wgsl; DRT v1)", "SPEC-P06 (không gian Π; perceptual_luma)", "SPEC-P10 (map_view_to_source cho TAT)", "SPEC-F04 (IPC)"]
---
# SPEC-P07 — HSL 8 dải + Color grading 3-way (N11, N12)

> Thuật ngữ: Concept Clarity §2 (working = **linear Rec.2020**, DEC-019), BR-007. Node theo SPEC-P02 `path-to-node.md`: **N11** HSL & Vibrance/Saturation (`hsl.*`, `vibrance`, `saturation`), **N12** Color grading (`grading.*`); cả hai là point-op trong "Color Mega-Pass" (IMP-GPU-008). Toán vibrance/saturation do **SPEC-P05** định nghĩa (REQ-P05-17b, plan P05 §6); P07 **lắp** chúng vào N11 và chốt thứ tự (đóng phía P07 của Q-P05-02). Dải da: **DEC-037** — (1) mục tiêu đánh giá Lab h_ab 42–55°; (2) dải bảo vệ h_ab 20–75° raised-cosine đỉnh 48° (định nghĩa và dùng ở SPEC-P08). Clean-room: hành vi HSL/Color Grading mô tả từ tài liệu người dùng công khai (manual Lightroom/ACR, Capture One — chỉ mô tả), không đọc mã GPL (darktable color balance rgb, RawTherapee).

## 1. Bối cảnh & mục tiêu
HSL và color grading là hai công cụ tạo "look" chủ đạo của trend VN/CN: 100 % preset trong `presets_vn.json`/`presets_cn.json` dùng HSL (Orange S −10…−20 / L +5…+15 cho da; Green H −30…−60, S ≤ −50; Blue H/S/L) và grading (Shadows H 190–220, Highlights H 40–60, S 5–15, Balance) — 11_VERIFIED_PARAMETERS. Mục tiêu:
1. 8 dải Đỏ/Cam/Vàng/Lục/Aqua/Lam/Tím/Magenta với trọng số **mềm, liên tục, tổng = 1** (TC-UNIT-CURVE-008/009), kéo Cam chỉ ảnh hưởng vùng cam (FR-038).
2. Ánh xạ hue **không gập** (không đảo thứ tự màu) với mọi tổ hợp slider; Lum là phép nhân tuyến tính scene-referred giữ sắc độ.
3. Color grading 3 vùng + Global theo độ sáng cảm nhận, Blending mượt không bậc thang, Balance dịch biên (FR-042, FR-043, FR-044).
4. TAT: kéo trên ảnh chỉnh đúng dải tại điểm (FR-039).
5. Cùng kết quả preview/1:1/export (point-op), CPU ≈ GPU.

## 2. Phạm vi
- Trong phạm vi:
  - `literaw-core::nodes::{hsl, grading}` (CPU reference f32) + WGSL `color/hsl.wgsl`, `color/grading.wgsl` (hàm trong Mega-Pass); lắp `vibsat_apply` (P05) vào N11.
  - Tâm dải, trọng số, gate chroma, công thức H/S/L; mặt nạ vùng S/M/H, tint, lum, Global, Blending, Balance.
  - IPC `dev_color_sample` (đọc màu + trọng số dải/vùng tại điểm) và hàm thuần `hsl_tat_patch` (phân bổ delta TAT theo trọng số).
  - Ngữ nghĩa Amount cho wheel (lerp vector cực — `lerp_polar`, CHG-007 / DEC-059).
- **Ngoài phạm vi (Out of scope):**
  - UI panel/color wheel (IMP-UI-008, SPEC-U03); Point Color (FR-040, v1); bảng "Tông da" (FR-041, v1 — SPEC-R03/L04).
  - Bảo vệ da tự động cho HSL/grading (`look.skin_protect` mặc định chỉ áp N13; muốn bảo vệ da qua cả N11–N12 thì preset đặt `look.skin_protect_scope = color_stack`, do N13 xử lý — REQ-P08-30, CHG-007; P07 không đổi N11/N12); hàm trọng số DEC-037 (SPEC-P08).
  - Camera Calibration (primaries R/G/B kiểu LR) — không có trong schema 1.0.
  - Mask cục bộ áp HSL/grading (M01).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P07-01 | Ubiquitous | N11 SHALL thực hiện theo thứ tự: vibrance → saturation (hàm P05, REQ-P05-17b) → HSL 8 dải; N12 SHALL chạy sau N11 và trước N13; mọi phép tính màu SHALL dùng OkLCh tính từ working linear Rec.2020 (`oklab_from_rec2020` của P04) và trả về Rec.2020 linear **không kẹp** (âm/ > 1 được phép; gamut map ở N18). | 02_PIPELINE N11/N12, DEC-019, Q-P05-02 |
| REQ-P07-02 | Ubiquitous | Tâm 8 dải SHALL được **tính** (f64, lúc khởi tạo) = hue OkLCh của màu sRGB HSV(H_k, 1, 1) tuyến tính hóa, với H = (0, 30, 60, 120, 180, 240, 270, 300)° cho Đỏ, Cam, Vàng, Lục, Aqua, Lam, Tím, Magenta (≈ 29,2 / 52,8 / 109,8 / 142,5 / 194,8 / 264,1 / 293,8 / 328,4°). | FR-038, plan §2.2 |
| REQ-P07-03 | Ubiquitous | Trọng số dải SHALL là: với h nằm giữa hai tâm liên tiếp (vòng tròn) c_k, c_k+1, `t = (h − c_k)/(c_k+1 − c_k)`, `w_k = cos²(πt/2)`, `w_k+1 = 1 − w_k`, các dải khác 0; do đó Σw = 1 (± 1e-6), mỗi w liên tục C¹ theo h và bằng 0 ngoài (c_k−1, c_k+1). | FR-038, TC-UNIT-CURVE-008, TC-UNIT-CURVE-009 |
| REQ-P07-04 | Ubiquitous | Mọi hiệu ứng HSL SHALL nhân với gate chroma `g_C = ss(0,01; 0,04; C)` (ss = smoothstep Hermite) để màu gần trung tính (hue không ổn định) không đổi; xám (C = 0) SHALL bit-identical qua N11 khi vibrance/saturation = 0. | plan §2.3 |
| REQ-P07-05 | Ubiquitous | Hue SHALL dịch `Δh = g_C·Σ_k w_k·D_k`, `D_k = (h_k/100)·0,3·gap_k±` (gap_k+ = c_k+1 − c_k nếu h_k ≥ 0, gap_k− = c_k − c_k−1 nếu h_k < 0; + = về phía dải kế tiếp, vd. Cam + → Vàng); ánh xạ h ↦ h + Δh SHALL tăng nghiêm ngặt trên vòng tròn (đạo hàm ≥ 0,05) với mọi tổ hợp slider (không gập/đảo màu). | FR-038, plan §2.4 |
| REQ-P07-06 | Ubiquitous | Saturation dải SHALL là `C' = C·max(0, 1 + g_C·Σ_k w_k·s_k/100)` (s = −100 ở tâm dải ⇒ C' = 0; +100 ⇒ ×2); L và h không đổi bởi bước này. | FR-038 |
| REQ-P07-07 | Ubiquitous | Luminance dải SHALL là phép nhân tuyến tính lên RGB working sau bước H/S: `rgb'' = rgb'·2^(E_L·g_C·Σ_k w_k·l_k/100)`, E_L = 1,0 EV (provisional) — giữ sắc độ (chromaticity) của pixel. | FR-038, BR-007 |
| REQ-P07-08 | Ubiquitous | Tham số trung tính (8 dải h/s/l = 0, vibrance = saturation = 0) SHALL làm N11 bị bỏ qua; grading trung tính (mọi wheel s = 0 và l = 0) SHALL làm N12 bị bỏ qua (blending/balance không ảnh hưởng khi mọi wheel trung tính); Mega-Pass fused vs unfused ΔE00 < 0,05. | IMP-GPU-008, TC-UNIT-CURVE-011 |
| REQ-P07-09 | Ubiquitous | Tại mục tiêu đánh giá da DEC-037(1) (Lab h_ab 48° ≈ OkLCh 42,6°), trọng số Cam SHALL ≥ 0,55 và tổng Đỏ + Cam = 1; kéo Hue Cam ±100 SHALL không đổi pixel có hue ≥ tâm Vàng (vd. lục, lam) (ΔE00 < 0,5). | US-034, TC-UNIT-CURVE-010, DEC-037 |
| REQ-P07-10 | Event | WHEN UI gọi `dev_color_sample(sessionId, x, y, radius)`, hệ thống SHALL trả trong ≤ 10 ms: OkLCh trung bình ô (2r+1)² (r ≤ 8) của **đầu vào N11** (xấp xỉ: đầu ra N08 ở level hiển thị + N09 CPU — không gồm N10/N10D), trọng số 8 dải (đã nhân g_C), trọng số 3 vùng grading; toạ độ view → nguồn qua `map_view_to_source` (P10). | FR-039, IMP-UI-008 |
| REQ-P07-11 | Event | WHEN người dùng kéo TAT với delta d (đơn vị slider) trên kênh ∈ {h, s, l}, `hsl_tat_patch(weights, channel, d, current)` SHALL trả patch tăng mỗi dải có w_k ≥ 0,1 thêm `round(d·w_k / max_j w_j)`, kẹp [−100, 100] (khi `max_j w_j < 0,1` SHALL trả patch rỗng); kéo trên da (Cam ≥ Đỏ) SHALL chỉnh Cam nhiều nhất. | FR-039, US-034, Q-P07-06 |
| REQ-P07-12 | Ubiquitous | Grading SHALL dùng `L_p = perceptual_luma(x)` (P06) và mặt nạ: `π = 0,5 − 0,25·β` (β = balance/100), `c_s = 0,6π`, `c_h = π + 0,4(1 − π)`, `τ = 0,22 + 0,2·B` (B = blending/100), `m_s⁰ = 1 − ss(c_s − τ, c_s + τ, L_p)`, `m_h⁰ = ss(c_h − τ, c_h + τ, L_p)`, `m_m⁰ = max(0, 1 − m_s⁰ − m_h⁰)`, rồi chuẩn hóa chia tổng; Σm = 1 (± 1e-5), mỗi m liên tục C¹ theo L_p; balance > 0 SHALL mở rộng vùng sáng (biên dịch xuống). | FR-042, FR-043, TC-UNIT-CURVE-013 |
| REQ-P07-13 | Ubiquitous | Tint grading SHALL cộng vào Oklab `(a, b) += L·κ·[Σ_z m_z·(s_z/100)·dir(h_z) + (s_G/100)·dir(h_G)]`, κ = 0,15, `dir(h)` = vector đơn vị (a, b) của Oklab màu sRGB HSV(h, 1, 1) (quy ước vòng sắc HSV tiêu chuẩn: 0° đỏ, 120° lục, 240° lam); tỉ lệ với L ⇒ hue tint không đổi theo phơi sáng. | FR-042, FR-044, plan §2.8 |
| REQ-P07-14 | Ubiquitous | Lum grading SHALL nhân RGB `2^(λ_L·(Σ_z m_z·l_z/100 + l_G/100))`, λ_L = 0,5 EV; ánh xạ ramp xám qua N12 SHALL tăng nghiêm ngặt với độ dốc log-log ≥ 0,25 cho mọi tổ hợp tham số; Blending 0→100 SHALL không tạo bậc thang (đạo hàm mặt nạ theo L_p ≤ 1,5/(2τ)). | FR-043, plan §2.9 |
| REQ-P07-15 | Unwanted | IF pixel đầu vào N11/N12 có NaN/±Inf THEN thành phần đó SHALL được coi = 0; C = 0 ⇒ hue định nghĩa = 0 (không NaN từ atan2); đầu ra SHALL hữu hạn với mọi đầu vào hữu hạn trong [−2¹⁶, 2¹⁶]. | TC-INT-PIPE-019, Hiến chương 12.1 |
| REQ-P07-16 | Ubiquitous | Amount (FR-119, BR-003) SHALL lerp tuyến tính h/s/l dải, blending, balance, vibrance, saturation; wheel grading SHALL lerp theo **vector cực** `(s·cos h, s·sin h)` rồi đổi về (h, s) (s = 0 ⇒ h giữ giá trị đích), ứng với `x-literaw.amount = lerp_polar` của P02 (REQ-P02-42); Amount > 100 SHALL kẹp vào khoảng schema. | FR-119, BR-003, DEC-059, CHG-007 |
| REQ-P07-17 | Ubiquitous | N11/N12 SHALL có tham chiếu CPU; GPU vs CPU (MT-1) ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter); chuỗi curve+HSL+grading mean ≤ 0,3, p95 ≤ 0,8; golden hồi quy HSL/Grading mean ≤ 0,08, p95 ≤ 0,25, SSIM ≥ 0,998. | TC-INT-PIPE-004, 04_GOLDEN §4 |
| REQ-P07-18 | State | WHILE người dùng kéo slider HSL/grading/wheel, frame preview (24MP fit) SHALL p95 ≤ 16/33/60 ms (Tier A/B/C); N11 + N12 trong Mega-Pass SHALL thêm ≤ 0,6 ms @L2 Tier B. | FR-038, FR-042, NFR-004, DEC-023 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P07-01** (REQ-P07-01, 02) — Given màu sRGB HSV(H_k,1,1), When tính tâm, Then khớp bảng ±0,1°; Given patch vibrance +50 rồi HSL Cam S −20, When N11, Then kết quả = vibsat(P05) rồi HSL (so CPU từng bước ± 1e-6); giá trị âm/ > 1 không bị kẹp.
  - Kiểm chứng: TC-UNIT-HSL-001
- **AC-P07-02** (REQ-P07-03) — Given h lưới 0,01° trên [0, 360), When tính w, Then |Σw − 1| < 1e-6, |w(h) − w(h+0,1°)| < 0,01, w_k = 0 ngoài (c_k−1, c_k+1).
  - Kiểm chứng: TC-UNIT-CURVE-008, TC-UNIT-CURVE-009
- **AC-P07-03** (REQ-P07-04, 06, 07) — Given xám C = 0 và patch C = 0,005, When mọi slider ±100, Then xám bit-identical, C = 0,005 đổi ≤ 1 %; Given patch tại tâm Cam, When Cam S −100 / +100 / L −100, Then C' = 0 / 2C / Y' = 0,5·Y (± 1e-4) và chromaticity xy giữ ± 1e-5.
  - Kiểm chứng: TC-UNIT-HSL-002
- **AC-P07-04** (REQ-P07-05) — Given proptest 10⁴ tổ hợp 8 slider hue ∈ [−100, 100], When ánh xạ h lưới 0,05°, Then tăng nghiêm ngặt (đạo hàm số ≥ 0,05), Cam +100 dịch tâm Cam +17,1° ± 0,1 (0,3 × 57,0°).
  - Kiểm chứng: TC-UNIT-HSL-003
- **AC-P07-05** (REQ-P07-08) — Given params mặc định / grading chỉ đổi blending, When render, Then N11/N12 `skipped`; HSL mọi slider 0 ⇒ ΔE00 < 0,01; fused vs unfused ΔE00 < 0,05.
  - Kiểm chứng: TC-UNIT-CURVE-011, TC-INT-HSL-001
- **AC-P07-06** (REQ-P07-09) — Given patch Lab h_ab 42°, 48°, 55° (C* 18–28, L* 50–80), When tính w, Then w_Cam(48°) ≥ 0,55, w_Đỏ + w_Cam = 1 trong 42–55°; When Hue Cam ±100 trên HSL sweep (G1), Then pixel hue ≥ 109,8° (Oklab) ΔE00 < 0,5; G3 chân dung Cam S −20/L +10: nền lục/lam ΔE00 < 0,5.
  - Kiểm chứng: TC-UNIT-CURVE-010, TC-GOLD-HSL-001
- **AC-P07-07** (REQ-P07-10, 11) — Given ảnh G3 đã render, When `dev_color_sample` tại má (r = 2), Then trả ≤ 10 ms, w_Cam ≥ w_Đỏ; When TAT d = +20 kênh s, Then patch {orange.s: +20, red.s: +round(20·w_Đỏ/w_Cam)} (dải w < 0,1 không đổi), kẹp [−100, 100]; toạ độ ngoài ảnh ⇒ `E_INVALID_ARG{path:"color_sample"}`.
  - Kiểm chứng: TC-INT-HSL-002, TC-UNIT-HSL-004
- **AC-P07-08** (REQ-P07-12) — Given L_p lưới 1e-4, blending ∈ {0, 50, 100}, balance ∈ {−100, 0, 100}, When tính mặt nạ, Then |Σm − 1| < 1e-5, |∂m/∂L_p| ≤ 1,5/(2τ) + 1e-3; balance +100 ⇒ L_p tại đó m_h = m_m nhỏ hơn so với balance 0.
  - Kiểm chứng: TC-UNIT-CURVE-013
- **AC-P07-09** (REQ-P07-13) — Given xám L = 0,2 / 0,5 / 0,8 (Oklab), When Shadows h 210 s 100, Then Δ(a,b)/L có hướng = dir(210°) ± 0,5° và độ lớn κ·m_s; nhân phơi sáng ×4 ⇒ hue tint không đổi ± 0,5°; Global s 50 cộng đều mọi L.
  - Kiểm chứng: TC-UNIT-CG-001
- **AC-P07-10** (REQ-P07-14) — Given proptest 10⁴ tổ hợp (l_z ∈ [−100,100], blending, balance), When ramp xám 2⁻¹²…2⁸ qua N12, Then tăng nghiêm ngặt, độ dốc log-log ≥ 0,25; gradient 16-bit sau N18 không có bậc (banding metric: không có bước ΔL* > 0,5 giữa pixel kề) với blending 0.
  - Kiểm chứng: TC-UNIT-CG-002, TC-GOLD-CG-001
- **AC-P07-11** (REQ-P07-15) — Given stress (NaN, ±Inf, 0, −2¹⁶, 2¹⁶, laser một kênh), When N11+N12 CPU và GPU, Then 0 NaN/Inf, xám tuyệt đối 0 giữ 0.
  - Kiểm chứng: TC-INT-PIPE-019
- **AC-P07-12** (REQ-P07-16) — Given before = mặc định, preset = Shadows (190°, 8) + Cam S −15, When Amount 50 / 200, Then Cam S = −8 (làm tròn) / −30; wheel 50 % = (190°, 4); before (30°, 10) → preset (190°, 8) ở 50 %: trung bình vector cực ⇒ (77,8° ± 0,5; 1,85 ± 0,05).
  - Kiểm chứng: TC-UNIT-HSL-005
- **AC-P07-13** (REQ-P07-17) — Given G1 (HSL sweep, hue wheel) + G3 + G4 + bộ R40 (golden manifest: 21 preset VN + 10 CN ở phần HSL/grading), When GPU (dgpu, igpu, software) vs CPU, Then ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter); curve+HSL+grading mean ≤ 0,3, p95 ≤ 0,8; hồi quy golden mean ≤ 0,08, p95 ≤ 0,25, SSIM ≥ 0,998.
  - Kiểm chứng: TC-INT-PIPE-004, TC-GOLD-HSL-002, TC-GOLD-CG-002
- **AC-P07-14** (REQ-P07-18) — Given Tier A/B/C 24MP fit, When kéo slider Cam S / wheel Shadows 60 Hz trong 5 s, Then frame p95 ≤ 16/33/60 ms; N11+N12 ≤ 0,6 ms @L2 Tier B; hồi quy > 10 % chặn merge.
  - Kiểm chứng: TC-PERF-HSL-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Slider HSL/grading → frame (24MP fit) | p95 ≤ 16 / 33 / 60 ms (A/B/C) | e2e (NFR-004, FR-038, FR-042) | TC-PERF-HSL-001 |
| N11 + N12 trong Mega-Pass @L2 / @L0 | ≤ 0,2 / 1,5 ms (A) · ≤ 0,6 / 4 ms (B) · ≤ 2 / 15 ms (C) | criterion | TC-PERF-HSL-001 |
| `dev_color_sample` | ≤ 10 ms | criterion | TC-INT-HSL-002 |
| Uniform | HslParams 224 B + GradingParams 96 B | naga | TC-UNIT-HSL-006 |
| CPU vs GPU (MT-1) | mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | parity | TC-INT-PIPE-004 |
| Golden hồi quy | mean ≤ 0,08 · p95 ≤ 0,25 · SSIM ≥ 0,998; da ΔH ≤ 1°, ΔC ≤ 1,5 khi không chỉnh Cam/Đỏ (04 §4) | golden | TC-GOLD-HSL-002, TC-GOLD-CG-002 |

## 6. UX, i18n, tooltip, hướng dẫn
- Key có sẵn: `edit.hsl.{hue, saturation, luminance, red, orange, yellow, green, aqua, blue, purple, magenta}`, `edit.grading.{shadows, midtones, highlights, global, blending, balance}`.
- Key **mới** (4 trường vi/en, `T-P07-15`): `edit.hsl.tat` (công cụ kéo trên ảnh), `edit.grading.link_preview` (xem vùng). Trục h/s/l của bánh xe màu giữ `x-literaw.i18n = null` trong `SPEC-P02` `params.schema.json` và dùng tooltip key cha `edit.grading.{shadows, midtones, highlights, global}` (đóng `Q-P07-05`, khớp `SPEC-P02` `path-to-node.md` §3).
- Tooltip đề xuất (vi) `edit.hsl.orange`: "Dải cam gồm phần lớn tông da châu Á. Giảm Bão hòa/tăng Sáng nhẹ để da trong; tránh dịch Sắc quá ±15."
- Rào chắn thẩm mỹ: không có giới hạn cứng ở P07; guardrail da (BR-013, ΔE 8) do SPEC-R06 đọc — P07 xuất API đo `skin_shift(before, after)` dùng DEC-037(1) (plan §2.12).
- Guide: `04-mau-sac-hsl-color-grading#hsl`, `#color-grading` (khớp `docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md` và `locales/*.json`, `DEC-102`).
- A11y: wheel điều khiển bằng bàn phím (←/→ hue 1°, ↑/↓ sat 1, Shift ×10), giá trị số kèm (U03).

## 7. Dữ liệu & hợp đồng
- `contracts/hsl_types.rs` — `BandCenters`, `band_weights`, `HslResolved`, `GradingResolved`, `zone_masks`, `ColorSample`, `hsl_tat_patch`, `lerp_wheel`, struct GPU (`literaw_core::params::{Hsl, HslBand, Grading, Wheel}`).
- `contracts/hsl_uniforms.wgsl` — `HslParams` (224 B), `GradingParams` (96 B), hàm `hsl_apply`, `grading_apply` (dùng chung `DrtParams`/`SkinBand`/`VibSatParams` của `color/common.wgsl` — `SPEC-P05`).
- `contracts/hsl_grading.schema.json` — khớp 100 % với phần `hsl`/`grading` trong `SPEC-P02` `params/2` (`params.schema.json`, đã gồm `amount: lerp_polar` cho `h`/`s` của wheel theo `REQ-P02-42`/`CHG-007` và `i18n: null` theo `Q-P07-05`) và schema IPC `ColorSample`.
- **Không thêm trường `DevelopParams`.** Quy ước preset nghiên cứu: `grading.midtones` (presets_cn) ⇒ `grading.mids` (P02) — L01 ánh xạ.
- IPC mới (SPEC-F04, `DEC-162`, đặt tại `crates/literaw-app/src/ipc/commands.rs` hoặc submodule `develop/color_sample_commands.rs` đăng ký trong `ipc::commands()`, dùng `#[tauri::command]` thuần + `ipc_guard_with_request`, không `#[specta::specta]`): `dev_color_sample(sessionId, x, y, radius) -> ColorSample`, `hsl_tat_patch(sample: ColorSample, channel: "h"|"s"|"l", delta: i16, current: Hsl) -> ParamPatch`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P04 Oklab (`literaw_color::oklab::OklabWork`, T-P04-05; `color/oklab.wgsl`, T-P04-10) + Mega-Pass (T-P04-07); P05 `vibsat.wgsl` (T-P05-19); P06 `perceptual_luma` (T-P06-02 CPU, T-P06-07 WGSL); P10 `map_view_to_source` (T-P10-08); P02 `params/2` + `NodeExec` (T-P02-01, T-P02-10, T-P02-24); F04 IPC (T-F04-03).
- Rủi ro: tâm dải từ sRGB HSV có thể lệch cảm nhận "Cam" so với các phần mềm phổ biến — Trend Curator kiểm bằng preset VN/CN (spike S-P07-1); hằng 0,3·gap, E_L, κ, λ_L **provisional** (đóng băng trước Beta — Q-P07-04).
- Rủi ro: preset nghiên cứu viết cho phần mềm khác (giá trị H/S/L, wheel) sẽ cho kết quả khác — chấp nhận; L02 có bảng chuyển đổi riêng.
- `dev_color_sample` bỏ qua N10/N10D (clarity/dehaze/sharpen có thể đổi màu nhẹ) — sai số hue < 2° (đo trên G3).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P07-01 — **Chốt (CHG-0016):** P07 giữ mục tiêu đánh giá **DEC-037(1)** (CIELAB D50 `h_ab` 42–55°, tâm 48°, C* 18–28) cho `REQ-P07-09`, `AC-P07-06` và API `skin_shift`; tại N11, P07 gọi nguyên `vibsat_apply` của `SPEC-P05` (Approved, hiện dùng `SkinBand` v1 Oklab tâm 58° ±22° theo `Q-P05-09` / `CHG-013`). Việc hợp nhất `ops::skin` của P05 sang `protect_weight` (`DEC-037(2)` / `DEC-058`, do `SPEC-P08` sở hữu) là CHG hậu kỳ trên P05 sau khi `SPEC-P08` triển khai (không sửa spec P05 Approved). Ghi nhận `TC-UNIT-CURVE-010/-015` trong `docs/08-qa/02_UNIT_TEST_PLAN.md` đã bỏ thang cũ `15–35°`; đối chiếu bổ sung DEC-037(1) cho `TC-UNIT-CURVE-010` theo dõi ở `T-P07-16` và `verification.md` §6.
- [x] Q-P07-02 — Đã đóng bởi CHG-007 / DEC-092: `look.skin_protect_scope {lut, color_stack}` (REQ-P02-43, REQ-P08-30); không cần trường mới ở N11/N12. (Câu gốc: preset nghiên cứu có `skin_protect: 0.6` toàn preset; P02 chỉ có `look.skin_protect` (N13). Có cần giảm hiệu ứng **HSL/grading** trên da khi bật (cần trường schema mới) hay chỉ LUT? — PO + Trend Curator + Imaging — S4)
- [x] Q-P07-03 — Đã đóng bởi CHG-007 / DEC-059: P02 thêm `amount: "lerp_polar"` (REQ-P02-42). (Câu gốc: P02 đặt `grading.*.h` amount = `none`; spec đề xuất lerp vector cực cho (h, s) của wheel (tránh nhảy hue khi Amount 0→100). Cần P02 thêm `amount: "lerp_polar"` (CHG). — Tech Lead (P02) + L01 — S4)
- [x] Q-P07-04 — **Chốt (CHG-0016):** Chấp nhận các hằng v1.0 hiện tại làm baseline thực thi (`HSL_CONSTS`: `hue_frac = 0.3`, `lum_ev = 1.0`, `gate_lo = 0.01`, `gate_hi = 0.04`; `GRADING_CONSTS`: `kappa = 0.15`, `lum_ev = 0.5`, `tau_min = 0.1`, `tau_span = 0.2`) gắn `HSL_IMPL_VERSION = "hsl-v1.0"` và `CG_IMPL_VERSION = "cg-v1.0"`. Tinh chỉnh qua spike `S-P07-1` (`T-P07-15`), cổng property đơn điệu `TC-UNIT-CG-002` (`T-P07-07`) và banding `TC-GOLD-CG-001` (`T-P07-09`) chuyển sang hạng mục đo trong `verification.md` §3/§6 và **đóng băng trước Beta (S8)**; nếu đổi hằng số ⇒ mở CHG và tăng `impl_version` (khớp lộ trình `process_version` của `Q-P05-13`). *CHG-0048: `tau_min = 0,22`, `CG_IMPL_VERSION = "cg-v1.1"`.*
- [x] Q-P07-05 — **Chốt (CHG-0016):** Giữ `x-literaw.i18n = null` trên `grading_wheel.{h, s, l}` trong `SPEC-P02` `params.schema.json` và dùng tooltip key cha `edit.grading.{shadows, midtones, highlights, global}` (khớp Approved `SPEC-P02` `path-to-node.md` §3 và `crates/literaw-core/src/params/mod.rs`); không thêm 3 tool-leaf `edit.grading.wheel_*` vào schema P02 (nếu UI `SPEC-U03` cần nhãn ngắn cho ô nhập số H/S/L thì U03 dùng chuỗi UI riêng, không đổi schema P02). Đã đồng bộ `spec.md` §6, `contracts/hsl_grading.schema.json`, `tasks.md` và `verification.md`.
- [x] Q-P07-06 — **Chốt (CHG-0016):** Giữ quy tắc phân bổ `REQ-P07-11` với ngưỡng `w_k ≥ 0,1` (`round(d·w_k / max_j w_j)`, kẹp `[−100, 100]`; trả patch rỗng khi `max_j w_j < 0,1`), khớp phân hoạch đơn vị cos² (tối đa 2 dải kề có `w > 0`), `FR-039` và `SPEC-U03` `REQ-U03-24`. UX xác nhận cảm giác kéo thực tế ở bước kiểm thử E2E/UAT (`verification.md` §6).
