---
id: SPEC-P06
title: Tone curve — point curve (PCHIP ≤ 16 điểm) + parametric 4 vùng/3 điểm chia + Fade, kênh RGB/R/G/B, không gian đường cong hiển thị (N09)
status: Approved
version: 0.2
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C) · UX/Content (C)
refs:
  fr: [FR-034, FR-035, FR-036, FR-037, FR-119]
  us: [US-036, US-039]
  nfr: [NFR-004, NFR-034, NFR-038, NFR-039]
  br: [BR-003, BR-007, BR-034]
  adr: [ADR-005]
  dec: [DEC-010, DEC-012, DEC-019, DEC-023, DEC-092, DEC-162]
  imp: [IMP-GPU-008, IMP-UI-007]
  depends: [SPEC-P02 (params/2 `curve.*`, NodeExec, cache, Amount metadata), SPEC-P04 (OETF sRGB, Oklab, MT-1, Color Mega-Pass), SPEC-P05 (DRT v1 — hằng số M_in, T, T⁻¹), SPEC-F04 (IPC)]
---
# SPEC-P06 — Tone curve (N09)

> Thuật ngữ: Concept Clarity §2 (scene-referred, working space **linear Rec.2020** — DEC-019), BR-007 (float linear, chuyển display-referred ở cuối). Node theo SPEC-P02 `path-to-node.md`: **N09** Tone curve, section `curve.*`, cache class none (fusion trong "Color Mega-Pass" — IMP-GPU-008). Đường cong được **đánh giá trong không gian hiển thị tạm** (đi qua DRT v1 của SPEC-P05 rồi mã hóa sRGB) và **giải ngược** về scene-linear — theo 02_IMAGE_PIPELINE N09 ("display-referred tạm … giải sau") và SPEC-P05 §7 (DRT v1 khả nghịch). Clean-room: hành vi parametric/point curve mô tả theo tài liệu người dùng công khai (manual Lightroom/darktable/RawTherapee — chỉ đọc mô tả, không đọc mã); nội suy theo bài báo Fritsch & Carlson 1980, Fritsch & Butland 1984.

## 1. Bối cảnh & mục tiêu
Tone curve là công cụ "look" quan trọng nhất sau Basic: mọi preset trend VN/CN trong `docs/06-research/presets_*.json` có `curve.rgb` (điểm đen nâng 0→10–18/255 kiểu "fade phim", trắng hạ 255→240–252) và nhiều look cần curve kênh Blue (11_VERIFIED_PARAMETERS). Mục tiêu:
1. Point curve ≤ 16 điểm, nội suy **đơn điệu không overshoot** (PCHIP), cho 4 kênh RGB/R/G/B (FR-034, FR-036).
2. Parametric 4 vùng (Highlights/Lights/Darks/Shadows) + 3 điểm chia, **luôn đơn điệu tăng** với mọi giá trị slider (FR-035).
3. Fade/nâng điểm đen bằng 1 slider (FR-037), hiển thị trên đồ thị.
4. Trục x/y của đồ thị = giá trị hiển thị mã hóa sRGB (khớp histogram U03 và quy ước 0–255 của preset), trong khi pipeline vẫn scene-linear, khả nghịch, không clip ngầm.
5. Một kết quả duy nhất cho preview, 1:1, export (point-op, không phụ thuộc level).

## 2. Phạm vi
- Trong phạm vi:
  - `literaw-core::nodes::curve` (CPU reference f32) + WGSL `color/curve.wgsl` (hàm gọi trong Color Mega-Pass hoặc pass riêng trước N10 khi N10/N10D hoạt động); `literaw-color::curvespace` (mã hóa/giải mã không gian đường cong Π cùng `perceptual_luma` / `perceptual_luma_inv`, dùng chung P07/P08/P09).
  - Nội suy PCHIP, parametric curve, Fade, ghép (compose) và **bake** 3 LUT 1D × 4096 (R, G, B).
  - Ngữ nghĩa Amount `lerp_points` cho mảng điểm (FR-119, BR-003) — hàm `curve::lerp`.
  - IPC không trạng thái `curve_sample(curve) -> CurveSamples` để editor (U03) vẽ đúng đường cong của engine.
  - Key i18n/tooltip cho control parametric (bổ sung), chế độ "khóa đơn điệu" của editor.
- **Ngoài phạm vi (Out of scope):**
  - UI curve editor (IMP-UI-007, SPEC-U03), histogram/cảnh báo clipping (FR-027), TAT kéo trên ảnh cho curve.
  - Curve **Luma** (chỉ độ sáng, giữ sắc) mà FR-036 nhắc ("R/G/B/Luma") — hoãn sang v1.x (Q-P06-01 đã chốt; 1.0 giữ 4 kênh `curve.{rgb,r,g,b}` theo SPEC-P02 `params/2`).
  - Chuyển đổi điểm curve 0–255 của preset/`.xmp` (`crs:ToneCurvePV2012*`) → [0,1] (SPEC-L01/L02; quy tắc ghi ở §7).
  - DRT, OETF, gamut mapping (P04/P05); tone vùng HL/Sh/W/B (P05 N08).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P06-01 | Ubiquitous | N09 SHALL áp đường cong trong **không gian đường cong Π**: `v = M_in·x`, `s = max(1, maxc v_c / v_max)`, `v̂ = v/s`, `v⁺ = max(v̂, 0)`, `r = v̂ − v⁺`, `y = M_in⁻¹·T(v⁺)`, `q = Ẽ(y)` (Ẽ = OETF sRGB IEC 61966-2-1 mở rộng lẻ `sign(y)·E(|y|)`); sau đường cong `q'`: `y' = Ẽ⁻¹(q')`, `w = clamp(M_in·y', 0, y_max)`, `x' = s·M_in⁻¹·(T⁻¹(w) + r)`; với M_in, T, y_max, v_max = T⁻¹(y_max) lấy từ DRT v1 (SPEC-P05). | 02_PIPELINE N09, BR-007, plan §2 |
| REQ-P06-02 | Ubiquitous | Với `q' = q` (đường cong đồng nhất), phép Π rồi Π⁻¹ SHALL khôi phục x với sai số tương đối so với `max_c|x_c|` ≤ 1e-5 khi `max_c (M_in·x)_c ≤ 16` và ≤ 1e-4 cho phần còn lại của [−2⁻⁴, 2¹⁶]³ (giới hạn làm tròn `q` f32 gần `v_max`, CHG-0026); xám 18,45 % SHALL có `q = 0,4667 ± 1e-4` (≈ 119/255). | plan §2.3 |
| REQ-P06-03 | Ubiquitous | Point curve không rỗng SHALL được nội suy bằng Hermite bậc 3 từng đoạn với hệ số góc PCHIP (Fritsch–Butland: trung bình điều hòa có trọng số ở nút trong, công thức 3 điểm bảo toàn hình dạng ở hai đầu; 2 điểm ⇒ đoạn thẳng); đường cong SHALL đi qua đúng mọi điểm (± 1e-6), SHALL không vượt `[min(y_k, y_k+1), max(y_k, y_k+1)]` trên mỗi đoạn, và SHALL kéo dài **hằng** ngoài `[x_0, x_n]`; mảng rỗng = đồng nhất. | FR-034, TC-UNIT-CURVE-001..004 |
| REQ-P06-04 | Unwanted | IF mảng điểm có > 16 điểm (`max_items`), đúng 1 điểm (`single_point`), x không tăng nghiêm ngặt (`strictly_increasing`), thành phần ngoài [0, 1] (`Range`) hoặc NaN/Inf (`NonFinite`), hoặc `curve.parametric.splits` không tăng nghiêm ngặt THEN validate (`literaw-core::params::validate`, P02 REQ-P02-07) SHALL từ chối **toàn bộ** patch với `E_INVALID_ARG` kèm JSON Pointer đầu tiên (`/curve/<kênh>` cho `max_items`/`single_point`/`strictly_increasing`, `/curve/<kênh>/<i>/<0|1>` cho `Range`/`NonFinite`, `/curve/parametric/splits` cho `splits`); không từ chối y giảm (Q-P06-02); N09 SHALL không bao giờ nhận dữ liệu không hợp lệ. | FR-034, TC-UNIT-CURVE-005 |
| REQ-P06-05 | Ubiquitous | Parametric curve SHALL được dựng từ 9 nút `x = (0, c₁, s₁, c₂, s₂, c₃, s₃, c₄, 1)` (c_r tâm vùng, s_i điểm chia) với độ lệch tâm `Δ_r = λ·(a_r/100)·w_r` (λ = 0,2; w_r độ rộng vùng), độ lệch tại điểm chia `Δ_s = clamp((Δ_r + Δ_r+1)/2, −λ·m, λ·m)` (m = min độ rộng hai vùng kề), hai đầu (0,0), (1,1), nội suy PCHIP; với mọi `a_r ∈ [−100, 100]` và điểm chia tăng nghiêm ngặt, đường cong SHALL **tăng nghiêm ngặt**, và mọi `a_r = 0` SHALL là đồng nhất. | FR-035, plan §3.2 |
| REQ-P06-06 | Ubiquitous | Fade SHALL là `F(q) = b + (1 − b)·q`, `b = 0,20·lift_blacks/100`; đường cong hợp thành cho kênh c ∈ {R, G, B} SHALL là `L_c = C_c ∘ F ∘ C_rgb ∘ P` (P parametric, C_rgb point RGB, C_c point kênh), mỗi hàm là đồng nhất khi tham số trung tính. | FR-036, FR-037, plan §3.3 |
| REQ-P06-07 | Ubiquitous | WHEN tham số `curve.*` đổi, CPU SHALL **bake** `L_R, L_G, L_B` tại `q_i = i/4095` (i = 0..4095) thành 3 LUT f32; GPU/CPU SHALL tra bằng nội suy tuyến tính (đọc chỉ số tường minh, không sampler phần cứng) và ngoại suy tuyến tính ngoài [0, 1] theo hệ số góc đoạn cuối; LUT SHALL khớp đánh giá trực tiếp ≤ 1e-5 tại điểm mẫu và ≤ 2e-4 giữa các điểm mẫu ở các ô có sup|L''| ≤ 2e4 (CHG-0035); đường cong chỉnh ảnh thông thường (điểm cách nhau ≥ 0,2) SHALL đạt ≤ 2e-4 ở mọi ô. | 02_PIPELINE N09, TC-UNIT-CURVE-006 |
| REQ-P06-08 | Ubiquitous | Nếu mọi point curve rỗng hoặc có y không giảm, đường cong hợp thành `L_c` SHALL không giảm trên [0, 1]; khi đó ánh xạ ramp xám trung tính x → x' SHALL không giảm; `L_c(0)` SHALL bằng mức đen hiển thị mong đợi (vd. điểm (0; 0,06) ⇒ `q'(0) = 0,06 ± 1e-6`). | FR-034, FR-037 |
| REQ-P06-09 | Ubiquitous | Point curve kênh R/G/B SHALL chỉ đổi kênh tương ứng của `q` (các kênh khác trong không gian Π bit-identical trước khi Π⁻¹); nâng điểm đen kênh B (điểm (0; 0,10) trên `curve.b`) SHALL làm vùng tối trung tính ngả lam (Oklab h ∈ [230°, 290°], C ≥ 0,02 ở `q = 0,05`). | FR-036, TC-UNIT-CURVE-007 |
| REQ-P06-10 | Ubiquitous | Tham số trung tính (4 mảng rỗng, parametric 0, splits mặc định hoặc bất kỳ, `lift_blacks = 0`) SHALL làm N09 bị **bỏ qua** (output key = input key, P02); Mega-Pass có/không N09 trung tính SHALL bit-identical. | IMP-GPU-008, REQ-P02-12 |
| REQ-P06-11 | Ubiquitous | Ngữ nghĩa Amount `lerp_points` SHALL là: `lerp(A, B, t)` đánh giá cả hai đường cong trên tập x = hợp các x của A, B (∪ {0, 1}); nếu > 16 điểm thì dùng 16 điểm đều `x_i = i/15`; `y = (1 − t)·C_A(x) + t·C_B(x)`; với t > 1 SHALL kẹp y ∈ [0, 1] và, nếu A và B đều không giảm, áp max tích lũy để giữ không giảm; t = 0 ⇒ C_A, t = 1 ⇒ C_B (± 1e-6 tại mọi x). Trường số (`parametric.*`, `lift_blacks`) dùng lerp tuyến tính (P02). | FR-119, BR-003 |
| REQ-P06-12 | Event | WHEN UI gọi `curve_sample(curve)`, hệ thống SHALL validate `curve` (trả `E_INVALID_ARG` nếu sai) rồi trả `CurveSamples{rgb, r, g, b}` mỗi mảng 257 giá trị `C(i/256)` (rgb = F ∘ C_rgb ∘ P; r/g/b = C_c) trong ≤ 1 ms, dùng **cùng mã** với bake (editor không tự nội suy); lệnh đăng ký qua `#[tauri::command]` thuần trong `literaw-app::ipc::commands` và bọc `ipc_guard` (DEC-162). | IMP-UI-007, FR-034 |
| REQ-P06-13 | Ubiquitous | N09 SHALL có tham chiếu CPU; GPU vs CPU (MT-1) SHALL đạt ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× hệ số adapter); chuỗi curve + HSL + grading SHALL đạt mean ≤ 0,3, p95 ≤ 0,8 (TC-INT-PIPE-004). | Concept §3, NFR-034 |
| REQ-P06-14 | Unwanted | IF pixel đầu vào có thành phần NaN/±Inf THEN N09 SHALL coi thành phần đó = 0 (và đếm `nonfinite_in` trong span debug); đầu ra SHALL hữu hạn với mọi đầu vào hữu hạn trong [−2¹⁶, 2²⁰]. | TC-INT-PIPE-019, Hiến chương 12.1 |
| REQ-P06-15 | State | WHILE người dùng kéo điểm/slider curve, frame preview (fit-screen 24MP) SHALL cập nhật p95 ≤ 16/33/60 ms (Tier A/B/C); bake 3 LUT SHALL ≤ 0,2 ms CPU; N09 trong Mega-Pass SHALL thêm ≤ 0,3 ms @L2 Tier B. | FR-034, NFR-004, DEC-023 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P06-01** (REQ-P06-01, 02) — Given lưới 33³ x ∈ [−2⁻⁴, 2¹⁶] (log-spaced) + ramp xám 2⁻¹⁶…2¹⁶, When Π rồi Π⁻¹ với đường cong đồng nhất, Then sai số tương đối (so với `max_c|x_c|`) ≤ 1e-5 khi `max_c (M_in·x)_c ≤ 16`, ≤ 1e-4 ở phần còn lại; xám 0,1845 ⇒ q = 0,4667 ± 1e-4; x > v_max (s > 1) khôi phục ≤ 1e-4 (CHG-0026).
  - Kiểm chứng: TC-UNIT-CRV-001
- **AC-P06-02** (REQ-P06-03) — Given điểm (0,0),(1,1), When đánh giá, Then f(x) = x ± 1e-6; Given proptest 10⁴ bộ 2–16 điểm x tăng, Then f(x_k) = y_k ± 1e-6, không overshoot trên mỗi đoạn, y không giảm ⇒ f không giảm; ngoài [x_0, x_n] hằng.
  - Kiểm chứng: TC-UNIT-CURVE-001, TC-UNIT-CURVE-002, TC-UNIT-CURVE-003, TC-UNIT-CURVE-004
- **AC-P06-03** (REQ-P06-04) — Given patch `curve.rgb` 17 điểm / x trùng / 1 điểm / NaN / y = 1,2 hoặc `curve.parametric.splits = [0.4, 0.35, 0.75]`, When `dev_set_params`, Then `E_INVALID_ARG` với JSON Pointer đầu tiên đúng quy ước `ParamError` (`/curve/rgb`, `/curve/rgb/<i>/<0|1>`, `/curve/parametric/splits`), `paramsVersion` không đổi; Given điểm có y giảm (x tăng nghiêm ngặt, trong [0, 1]), Then validate chấp nhận.
  - Kiểm chứng: TC-UNIT-CURVE-005, TC-UNIT-CRV-002
- **AC-P06-04** (REQ-P06-05) — Given proptest 10⁴ tổ hợp `a_r ∈ [−100,100]`, splits hợp lệ ngẫu nhiên, When dựng P, Then P(0) = 0, P(1) = 1, P tăng nghiêm ngặt (P(q+1e-3) − P(q) > 0 trên lưới 4096); mọi a = 0 ⇒ |P(q) − q| ≤ 1e-6; Shadows +100 (splits mặc định) ⇒ P(0,125) = 0,175 ± 1e-4.
  - Kiểm chứng: TC-UNIT-CRV-003
- **AC-P06-05** (REQ-P06-06, 08) — Given `lift_blacks = 25` (b = 0,05), When bake, Then L(0) = 0,05, L(1) = 1 (± 1e-6); Given preset `vn-kem-01` curve `[[0,15],[64,70],[192,200],[255,250]]/255`, Then L không giảm, L(0) = 15/255; ramp xám N09 đầu ra không giảm.
  - Kiểm chứng: TC-UNIT-CRV-004, TC-GOLD-CRV-001
- **AC-P06-06** (REQ-P06-07) — Given 10³ đường cong ngẫu nhiên (PCHIP 2–16 điểm + parametric + fade), When bake 4096, Then |LUT − trực tiếp| ≤ 1e-5 tại q_i, ≤ 2e-4 tại 10⁵ điểm ngẫu nhiên trừ các ô có sup|L''| > 2e4 (CHG-0035); bộ đường cong thông thường đạt ≤ 2e-4 ở mọi ô; ngoại suy q ∈ [−0,1; 1,1] liên tục tại 0 và 1.
  - Kiểm chứng: TC-UNIT-CURVE-006
- **AC-P06-07** (REQ-P06-09) — Given patch xám + màu, When chỉ đặt `curve.r`, Then q_G, q_B bit-identical với đầu vào trong Π; When `curve.b = [(0;0,10),(1;1)]`, Then pixel xám có q = 0,05 sau N09→N18 có Oklab h ∈ [230°, 290°], C ≥ 0,02 (FR-036 "fade xanh").
  - Kiểm chứng: TC-UNIT-CURVE-007, TC-GOLD-CRV-002
- **AC-P06-08** (REQ-P06-10) — Given params mặc định, When render, Then span N09 `skipped`, key output = key input; Mega-Pass có N09 trung tính vs không: hash bằng nhau.
  - Kiểm chứng: TC-INT-CRV-001
- **AC-P06-09** (REQ-P06-11) — Given A = đồng nhất, B = preset curve, When lerp t = 0 / 0,5 / 1 / 2, Then t = 0 ⇒ A, t = 1 ⇒ B (± 1e-6), t = 0,5 ⇒ trung bình điểm-điểm, t = 2 ⇒ y ∈ [0,1] và không giảm; số điểm ≤ 16.
  - Kiểm chứng: TC-UNIT-CRV-005
- **AC-P06-10** (REQ-P06-12) — Given curve bất kỳ, When `curve_sample`, Then 4 mảng 257 phần tử khớp bake (nội suy) ≤ 1e-6, thời gian ≤ 1 ms (criterion); kiểu TS sinh bởi tauri-specta.
  - Kiểm chứng: TC-UNIT-CRV-006, TC-PERF-CRV-001
- **AC-P06-11** (REQ-P06-13, 14) — Given G1 (ramp, hue wheel, stress âm nhỏ/0/2¹⁶/NaN) + G2 (10 ảnh) + bộ curve R30 (golden manifest), When GPU (dgpu, igpu, software) vs CPU, Then ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter); 0 NaN/Inf; golden hồi quy Curve: mean ≤ 0,08, p95 ≤ 0,25, SSIM ≥ 0,998 (04_GOLDEN §4).
  - Kiểm chứng: TC-INT-PIPE-004, TC-INT-PIPE-019, TC-GOLD-CRV-003
- **AC-P06-12** (REQ-P06-15) — Given Tier A/B/C, 24MP fit-screen, When kéo 1 điểm curve 60 lần/s trong 5 s, Then frame p95 ≤ 16/33/60 ms; bake ≤ 0,2 ms; N09 trong Mega-Pass ≤ 0,3 ms @L2 Tier B; hồi quy > 10 % chặn merge.
  - Kiểm chứng: TC-PERF-CRV-002

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Kéo điểm curve → frame (24MP fit) | p95 ≤ 16 / 33 / 60 ms (Tier A/B/C) | e2e timestamp (NFR-004) | TC-PERF-CRV-002 |
| Bake 3 LUT 4096 (CPU) | ≤ 0,2 ms | criterion | TC-PERF-CRV-002 |
| N09 trong Mega-Pass @L2 / @L0 24MP | ≤ 0,1 / 0,8 ms (A) · ≤ 0,3 / 2 ms (B) · ≤ 1 / 8 ms (C) | criterion GPU timestamp | TC-PERF-CRV-002 |
| `curve_sample` | ≤ 1 ms | criterion | TC-PERF-CRV-001 |
| VRAM | 3 × 4096 × 4 B = 48 KiB storage buffer | wgpu alloc counter | TC-PERF-CRV-002 |
| CPU vs GPU (MT-1) | ΔE00 mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | parity | TC-INT-PIPE-004 |
| Golden hồi quy (Curve) | mean ≤ 0,08 · p95 ≤ 0,25 · SSIM ≥ 0,998 | golden 04 §4 | TC-GOLD-CRV-003 |
| Preview vs export | point-op ⇒ bit-identical cùng level; SSIM ≥ 0,98 (BR-034) | golden | TC-GOLD-CRV-003 |

## 6. UX, i18n, tooltip, hướng dẫn
- Key có sẵn (locale): `edit.curve.point`, `edit.curve.parametric`, `edit.curve.channel`, `edit.curve.lift_blacks`.
- Key **mới** (đã chốt theo Q-P06-03, 4 trường vi/en, `tooltip_short` ≤ 80 ký tự — DEC-010): `edit.curve.param_highlights`, `edit.curve.param_lights`, `edit.curve.param_darks`, `edit.curve.param_shadows`, `edit.curve.param_splits`, `edit.curve.monotone_lock`, `edit.curve.reset_channel`. SPEC-P02 (đã Approved) hiện ánh xạ cả 5 lá parametric vào `edit.curve.parametric`; cập nhật `x-literaw.i18n` của P02 sẽ thực hiện qua CHG riêng ở T-P06-15 (Hiến chương 6.1).
- Tooltip đề xuất (vi) `edit.curve.lift_blacks`: "Nâng điểm đen để có cảm giác phim mờ; 25 ≈ đen 13/255. Không làm đổi điểm trắng."
- Editor (U03, hành vi phối hợp): trục x/y = giá trị hiển thị 0–255 (hiển thị) / [0,1] (lưu); **khóa đơn điệu** bật mặc định (kéo điểm không vượt y điểm kề) — tắt được để tạo đường cong đảo có chủ đích (Q-P06-02 đã chốt; engine chấp nhận y giảm); double-click điểm = xóa; double-click nền = reset kênh (FR-031).
- Guide: `04-mau-sac-hsl-color-grading#duong-cong` (khớp `locales/{vi,en}.json` và `docs/05-ux/user-guide/vi/04-mau-sac-hsl-color-grading.md`).
- A11y: điểm curve chọn được bằng Tab, di chuyển bằng mũi tên (1/255), Shift ×10; giá trị đọc được bằng trình đọc màn hình (U03).

## 7. Dữ liệu & hợp đồng
- `contracts/curve_types.rs` — `CurveResolved`, `Pchip`, `ParametricCurve`, `CurveConsts`, `curvespace::{encode, decode, perceptual_luma, perceptual_luma_inv}`, `curve::{bake, lerp, sample}`, `CurveSamples` (IPC), `CurveParamsGpu` (bytemuck).
- `contracts/curve_uniforms.wgsl` — `CurveParams` (uniform 32 B) + binding LUT `array<f32, 12288>` + hàm `curve_apply`, `perceptual_luma`, `perceptual_luma_inv`.
- `contracts/curve.schema.json` — bản kỳ vọng phần `curve` (sinh từ Rust `literaw-core::params::Curve` — DEC-012) + schema `CurveSamples`.
- **Không thêm trường `DevelopParams`** (dùng `curve.{rgb,r,g,b,parametric,lift_blacks}` của SPEC-P02 `params/2`).
- Quy ước nhập (cho L01/L02, đã chốt Q-P06-06 và áp dụng tại SPEC-L01 `contracts/amount-rules.md`): điểm 0–255 ⇒ chia 255, làm tròn 1e-4; trùng x sau làm tròn ⇒ giữ điểm sau; > 16 điểm ⇒ lấy mẫu lại 16 điểm đều theo REQ-P06-11.
- IPC mới (SPEC-F04, cộng thêm): `curve_sample(curve) -> Result<CurveSamples, IpcError>` (không cần session; đăng ký tại `crates/literaw-app/src/ipc/commands.rs`, không dùng `#[specta::specta]` theo DEC-162).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P05 DRT v1 (T-P05-03/04) — đổi hằng DRT ⇒ đổi `impl_version` N09 (golden curve đổi theo); P04 OETF sRGB + Mega-Pass (T-P04-07); P02 validate + Amount metadata.
- Rủi ro: hành vi không giống hệt Lightroom vì không gian đường cong là DRT v1 + sRGB (không phải profile tone curve của Adobe) ⇒ preset nhập `.xmp` sẽ khác nhẹ (NFR-036 thuộc L02); giảm bằng golden so sánh hành vi trên ảnh G7.
- Kẹp `w ∈ [0, y_max]` có thể mất thông tin khi đường cong đẩy kênh ra ngoài [0,1] hiển thị (đường cong dốc ở hai đầu) — ghi nhận, đếm `clamped_out` trong span debug.
- Inset/outset của DRT làm curve kênh R ảnh hưởng nhẹ G/B sau N18 khi gamut map — chấp nhận (đo trong TC-GOLD-CRV-002).

## 9. Câu hỏi mở (đã chốt trước Approved)
- [x] Q-P06-01 — FR-036 ghi "R/G/B/**Luma**"; schema P02 `params/2` chỉ có `curve.{rgb,r,g,b}`. Có thêm `curve.luma` ở 1.0 không? — PO + Imaging — S3 → **Chốt 2026-12-19:** **Không thêm `curve.luma` ở 1.0** (hoãn sang v1.x). Giữ 4 kênh `curve.{rgb,r,g,b}` khớp `DevelopParams` (`params/2`, SPEC-P02 đã Approved và merge) cũng như SPEC-L01/SPEC-U03; không mở rộng schema. Ghi nhận thu hẹp phạm vi FR-036 trong `verification.md` §6.
- [x] Q-P06-02 — FR-034 "không đảo ngược tone (monotone)": spec hiểu = nội suy bảo toàn hình dạng + editor mặc định khóa đơn điệu, **engine vẫn chấp nhận** y giảm (đường cong đảo có chủ đích). Hay validate phải từ chối y giảm? — BA + UX — S3 → **Chốt 2026-12-19:** **Giữ thiết kế spec**: `validate()` không từ chối y giảm (chỉ bắt buộc x tăng nghiêm ngặt, 2..16 điểm, [0, 1]), khớp `crates/literaw-core/src/params/validate.rs` đã merge; PCHIP bảo toàn hình dạng đảm bảo dữ liệu y không giảm ⇒ đầu ra không giảm (REQ-P06-03/-08); editor U03 bật mặc định `monotone_lock` và cho phép tắt.
- [x] Q-P06-03 — P02 gán `x-literaw.i18n = edit.curve.parametric` cho cả 5 lá parametric; cần 5 key riêng (§6) ⇒ CHG nhỏ P02 `params.schema.json`. — Tech Lead (P02) + Content — S3 → **Chốt 2026-12-19:** **Dùng 5 key riêng** `edit.curve.param_{highlights,lights,darks,shadows,splits}` cùng `edit.curve.{monotone_lock,reset_channel}` (đủ 4 trường vi/en, DEC-010, Hiến chương 6.1). Không sửa trực tiếp SPEC-P02 đã Approved; thêm key vào `locales/{vi,en}.json` ở T-P06-13 và mở CHG cập nhật `x-literaw.i18n` của P02 ở T-P06-15.
- [x] Q-P06-04 — Hằng λ = 0,2 (biên độ parametric) và b = 0,20 (Fade 100) là **provisional**; Imaging tinh chỉnh bằng spike S-P06-1 trước Beta; đổi ⇒ `impl_version`. Liên quan Q-P05-13 (process version). — Imaging — S4 → **Chốt 2026-12-19:** **Giữ `λ = 0,2` và `fade_k = 0,20` (`CURVE_CONSTS`) làm chuẩn triển khai v1**; chạy spike S-P06-1 (`T-P06-14`) và **đóng băng trước Beta (S8)** đồng bộ `Q-P05-13` (DRT v1 + `process_version` P13); mọi thay đổi sau đó tăng `CURVE_IMPL_VERSION` và `NodeDesc.impl_version` của N09. Chuyển mục đo/duyệt vào `verification.md` §3.
- [x] Q-P06-05 — Thứ tự hợp thành `C_c ∘ F ∘ C_rgb ∘ P` (kênh sau RGB, Fade trước kênh để curve B nhuộm được Fade) — UX/Imaging xác nhận so với kỳ vọng người dùng LR. — Imaging + UX — S3 → **Chốt 2026-12-19:** **Chốt thứ tự `L_c = C_c ∘ F ∘ C_rgb ∘ P`** (parametric → point RGB → Fade → point kênh R/G/B) để Fade hiện trực tiếp trên đường RGB (FR-037) và curve kênh B/G/R nhuộm được vùng đen đã nâng (FR-036 "fade xanh"). Xác nhận thẩm mỹ trên ảnh G7 trong spike S-P06-1 (`verification.md` §3).
- [x] Q-P06-06 — Preset JSON trong `docs/06-research` lưu curve 0–255 (`[[0,15],…]`) trong khi P02 lưu [0,1]: L01 xác nhận quy tắc chuyển §7 khi soạn schema preset. — L01 owner — S7 → **Chốt 2026-12-19:** **Chốt quy tắc chuyển đổi ở §7** (chia 255, làm tròn `1e-4`; trùng x sau làm tròn ⇒ giữ điểm sau; `> 16` điểm ⇒ lấy mẫu lại 16 điểm đều theo REQ-P06-11). Đã đồng bộ khớp hoàn toàn với SPEC-L01 (`contracts/amount-rules.md` §5, `preset.schema.json`).
