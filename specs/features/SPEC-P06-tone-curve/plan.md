---
id: PLAN-P06
spec: SPEC-P06
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P06 Tone curve (N09)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 4.1 Float tuyến tính scene-referred | Đạt | Đường cong đánh giá trong không gian Π rồi **giải ngược** về scene-linear; Π dùng DRT v1 khả nghịch (P05). |
| 4.2 CPU reference + golden | Đạt | `literaw-core::nodes::curve` f32; parity MT-1; golden R30. |
| 4.3 Không clip ngầm | Đạt (có ghi chú) | Giá trị > v_max xử lý bằng hệ số tỉ lệ s (không mất); âm xử lý bằng phần dư r; kẹp duy nhất `w ∈ [0, y_max]` khi đường cong đẩy kênh ra ngoài phạm vi hiển thị — tài liệu hóa + đếm. |
| 4.4 Test trước | Đạt | Mọi task có TC viết trước. |
| 5/6 i18n, tooltip | Đạt | Key mới §6 spec; không chuỗi hardcode. |
| 9 Clean-room | Đạt | PCHIP theo Fritsch & Carlson 1980 / Fritsch & Butland 1984 (bài báo); hành vi parametric theo manual công khai; không đọc mã darktable/RawTherapee (GPL). |
| 10 Test-first | Đạt | proptest đơn điệu/endpoint trước cài đặt. |

## 2. Thiết kế
### 2.1 Vị trí mã
- `crates/literaw-color/src/curvespace.rs` — Π / Π⁻¹ và `perceptual_luma` / `perceptual_luma_inv` (dùng chung P07 `L_p`, P08, P09 N10D).
- `crates/literaw-core/src/nodes/curve/{mod,pchip,parametric,bake,lerp,node,key}.rs` — CPU reference + `CurveResolved::from_params` + `is_identity`; nhánh kiểm tra `curve` (`single_point`, `splits` `strictly_increasing`) trong `crates/literaw-core/src/params/validate.rs`.
- `crates/literaw-gpu/shaders/color/curve.wgsl` — `curve_apply`, `perceptual_luma`, `perceptual_luma_inv` (dùng `DrtParams`/`drt_t`/`drt_t_inv` từ `color/common.wgsl` của P05 và `srgb_oetf`/`srgb_eotf` từ `color/transfer.wgsl` của P04; gọi trong Mega-Pass `color_mega.wgsl` của IMP-GPU-008 với `override HAS_CURVE` khi N10/N10D trung tính, hoặc pass riêng ngay sau N08 khi N10/N10D hoạt động).
- `crates/literaw-app/src/develop/curve_commands.rs` + đăng ký `crates/literaw-app/src/ipc/{commands,mod}.rs` — IPC `curve_sample` (plain `#[tauri::command]` + `ipc_guard`, không dùng `#[specta::specta]` theo DEC-162).

### 2.2 Luồng dữ liệu
```mermaid
flowchart LR
  P[params.curve] -->|CPU: resolve + bake 3×4096| L[(LUT storage buffer 48 KiB)]
  X["working RGBA16F (sau N08)"] --> MP["N09 curve_apply (fuse Mega-Pass khi N10/N10D trung tính; pass riêng trước N10 khi N10/N10D bật)"]
  L --> MP
  MP --> Y["working RGBA16F (→ N10/N10D → N11 N12 N13)"]
```
Bake chạy trên luồng gọi `dev_set_params` (≤ 0,2 ms), upload `queue.write_buffer`; khóa cache Mega-Pass gồm `blake3(LUT bytes)` (thay cho hash params để hai params tương đương ngữ nghĩa cùng khóa).

### 2.3 Không gian đường cong Π (REQ-P06-01, -02)
Hằng từ DRT v1 (P05 plan §7, tính f64 lúc khởi tạo): `M_in` (inset s = 0,12, w = Rec.2020 Y), `c = 1,4`, `k^c = g^(c−1)(1−g)`, `g = 0,1845`, `y_max = 1 − 2⁻¹⁰`, `v_max = T⁻¹(y_max) = k·(y_max/(1−y_max))^(1/c) ≈ 75,32`.
```
encode(x):                                   // x ∈ R³ working, hữu hạn (NaN/Inf → 0 trước)
  v  = M_in·x
  s  = max(1, max_c(v_c) / v_max)            // giữ highlight cực lớn: tỉ lệ hóa, không kẹp
  v̂  = v / s ;  v⁺ = max(v̂, 0) ;  r = v̂ − v⁺   // r ≤ 0: phần âm đi vòng qua đường cong
  y  = M_in⁻¹ · T(v⁺)                         // hiển thị tuyến tính Rec.2020 (= DRT v1 forward)
  q  = Ẽ(y),  Ẽ(t) = sign(t)·E(|t|)           // E = OETF sRGB: 12,92 t (t ≤ 0,0031308) | 1,055 t^(1/2,4) − 0,055
decode(q', s, r):
  y' = Ẽ⁻¹(q')
  w  = clamp(M_in·y', 0, y_max)               // kẹp duy nhất; đếm `clamped_out` (debug)
  x' = s · M_in⁻¹ · (T⁻¹(w) + r)
```
Chứng minh đồng nhất: q' = q ⇒ y' = y ⇒ M_in·y' = T(v⁺) ∈ [0, y_max] (vì v⁺ ≤ v_max) ⇒ T⁻¹ = v⁺ ⇒ x' = s·M_in⁻¹·v̂ = x.
Xám 0,1845: v = 0,1845 (hàng M_in tổng 1), T = 0,1845, y = 0,1845, q = E(0,1845) = 0,46670.
`pow(0, ·)` trong WGSL không xác định ⇒ dùng sàn 1e-20 như `drt_t` (P05); CPU dùng cùng sàn.
Độ sáng cảm nhận vô hướng dùng chung (P07 `L_p`, P08, P09 N10D):
```
perceptual_luma(x)     = E(min(T(clamp(Y(x), 0, v_max)), y_max)),   Y(x) = 0,2627·R + 0,6780·G + 0,0593·B
perceptual_luma_inv(p) = T⁻¹(min(E⁻¹(clamp(p, 0, 1)), y_max))       // Ψ⁻¹ cho SPEC-P09 REQ-P09-07
```

### 2.4 Point curve — PCHIP (REQ-P06-03)
Cho n+1 điểm (x_k, y_k), x tăng nghiêm ngặt, n ≥ 1:
```
h_k = x_{k+1} − x_k ;  δ_k = (y_{k+1} − y_k)/h_k                         k = 0..n−1
n = 1: d_0 = d_1 = δ_0 (đoạn thẳng)
nút trong k = 1..n−1:
  nếu δ_{k−1}·δ_k ≤ 0: d_k = 0
  ngược lại: w₁ = 2h_k + h_{k−1}, w₂ = h_k + 2h_{k−1};  d_k = (w₁ + w₂) / (w₁/δ_{k−1} + w₂/δ_k)
đầu trái (n ≥ 2): d_0 = ((2h_0 + h_1)δ_0 − h_0 δ_1)/(h_0 + h_1)
  nếu sign(d_0) ≠ sign(δ_0): d_0 = 0 ; ngược lại nếu sign(δ_0) ≠ sign(δ_1) và |d_0| > 3|δ_0|: d_0 = 3δ_0
đầu phải: đối xứng (dùng h_{n−1}, h_{n−2}, δ_{n−1}, δ_{n−2})
đánh giá trên [x_k, x_{k+1}]: t = (x − x_k)/h_k
  C(x) = (2t³−3t²+1)y_k + (t³−2t²+t)h_k d_k + (−2t³+3t²)y_{k+1} + (t³−t²)h_k d_{k+1}
ngoài: x < x_0 ⇒ y_0 ; x > x_n ⇒ y_n
```
Tính chất: nằm trong vùng Fritsch–Carlson ⇒ đơn điệu trên mỗi đoạn dữ liệu đơn điệu và không overshoot (TC-UNIT-CURVE-004). Tính f64 trên CPU (bake), kết quả lưu f32.

### 2.5 Parametric (REQ-P06-05)
```
s₁ < s₂ < s₃ (splits); biên vùng: [0,s₁], [s₁,s₂], [s₂,s₃], [s₃,1] ; w_r = độ rộng ; c_r = tâm
a = (shadows, darks, lights, highlights) / 100 ;  λ = 0,2
Δ_r = λ·a_r·w_r
Δ_s(i) = clamp((Δ_i + Δ_{i+1})/2, −λ·m_i, λ·m_i),  m_i = min(w_i, w_{i+1})      // tại s_i
nút: (0,0), (c₁, c₁+Δ₁), (s₁, s₁+Δ_s1), (c₂, c₂+Δ₂), (s₂, s₂+Δ_s2), (c₃, c₃+Δ₃), (s₃, s₃+Δ_s3), (c₄, c₄+Δ₄), (1,1)
P = PCHIP(nút)
```
Chứng minh nút tăng nghiêm ngặt: giữa c_r và s_r: `w_r/2 + Δ_s − Δ_r ≥ w_r/2 − λm − λw_r ≥ w_r(1/2 − 2λ) = 0,1·w_r > 0`; giữa s_r và c_{r+1}: `≥ w_{r+1}(1/2 − 2λ) > 0`; hai đầu: `≥ w(1/2 − λ) > 0`. PCHIP trên dữ liệu tăng nghiêm ngặt ⇒ tăng nghiêm ngặt. Ví dụ: Shadows +100, splits mặc định ⇒ (0,125 → 0,175) ≈ 32/255 → 45/255.

### 2.6 Fade & hợp thành (REQ-P06-06)
`F(q) = b + (1−b)q`, `b = 0,20·lift/100` (lift 25 ⇒ b = 0,05 ≈ 13/255, khớp dải 10–15/255 của 11_VERIFIED_PARAMETERS). `L_c(q) = C_c(F(C_rgb(P(q))))`.

### 2.7 Bake & tra (REQ-P06-07)
```
for c in R,G,B: for i in 0..4096: LUT[c·4096 + i] = L_c(i/4095)       // f64 → f32
tra(q): nếu q ≤ 0: LUT[0] + (q − 0)·(LUT[1]−LUT[0])·4095
        nếu q ≥ 1: LUT[4095] + (q − 1)·(LUT[4095]−LUT[4094])·4095
        ngược lại: t = q·4095, i = min(floor(t), 4094), f = t − i;  LUT[i] + f·(LUT[i+1] − LUT[i])
```
Sai số nội suy tuyến tính ≤ h²/8·max|L''| = 7,5e-9·max|L''| ⇒ ≤ 2e-4 khi |L''| ≤ 2,6e4 (đường cong rất dốc, điểm cách nhau cỡ 0,01, vượt — chấp nhận theo CHG-0035; test chỉ đòi 2e-4 ở ô có sup|L''| ≤ 2e4, và ở mọi ô với đường cong thông thường).

### 2.8 Amount `lerp_points` (REQ-P06-11)
```
X = sort(dedup(xs(A) ∪ xs(B) ∪ {0, 1}))      // điểm rỗng ⇒ đồng nhất, x = {0,1}
nếu |X| > 16: X = {i/15}
y_i = (1−t)·C_A(X_i) + t·C_B(X_i)
t > 1: y_i = clamp(y_i, 0, 1); nếu A,B đều không giảm: y_i = max(y_i, y_{i−1})
kết quả: nếu mọi |y_i − X_i| ≤ 1e-6 ⇒ [] (đồng nhất)
```
Lưu ý: kết quả trung gian là xấp xỉ khi |X| > 16 (lấy mẫu lại) — sai số so lerp trên đường cong liên tục ≤ 0,01 (đo, báo cáo).

### 2.9 Uniform & kernel
`CurveParams` 32 B (cờ kênh có hiệu lực + hằng Π), LUT `var<storage, read> curve_lut: array<f32, 12288>`. Cờ `override HAS_CURVE: bool` trong Mega-Pass; khi chỉ RGB/fade đổi vẫn tra 3 kênh (đơn giản, rẻ). Chi tiết: `contracts/curve_uniforms.wgsl`.

### 2.10 Cache key
- N09 không có cache riêng (fusion). Khóa Mega-Pass ext += `blake3(lut_bytes)` nếu N09 hoạt động, `"drt-v1.0"` (Π phụ thuộc DRT), `curve_impl = "crv-v1.0"`.
- Trung tính ⇒ không thêm gì (REQ-P06-10).

## 3. Contracts
- `contracts/curve_types.rs` (Rust, nguồn sự thật — DEC-012), `contracts/curve_uniforms.wgsl` (layout uniform, kiểm offset bằng naga reflect tại `crates/literaw-core/tests/curve_layout.rs` — TC-UNIT-CRV-007), `contracts/curve.schema.json` (bản kỳ vọng sinh bởi schemars; CI diff; 5 key i18n parametric áp lên P02 qua CHG ở T-P06-15), IPC `curve_sample` (tauri-specta, xuất `ui/src/lib/ipc/bindings.ts`), key i18n §6 spec.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | Π round-trip; PCHIP qua điểm/không overshoot/đơn điệu/hằng ngoài; validate; parametric tăng nghiêm ngặt; Fade; bake vs trực tiếp; kênh độc lập; lerp; layout uniform | TC-UNIT-CURVE-001…007, TC-UNIT-CRV-001…007 |
| Golden | preset VN (curve fade), curve B fade xanh, bộ R30 trên G1/G2 | TC-GOLD-CRV-001…003 |
| Integration | parity CPU/GPU, curve+HSL+grading, NaN, skip node | TC-INT-PIPE-004, TC-INT-PIPE-019, TC-INT-CRV-001 |
| Perf | bake, `curve_sample`, N09 trong Mega-Pass, kéo điểm → frame | TC-PERF-CRV-001, TC-PERF-CRV-002 |

## 5. Rollout
- S3: Π + PCHIP + parametric + bake CPU (mở khóa golden), WGSL trong Mega-Pass (cùng T-P04-07 / IMP-GPU-008), IPC `curve_sample` (mở khóa IMP-UI-007).
- S4: lerp_points cho L01; i18n parametric; perf Tier C.
- Không đổi schema sidecar; không cần migration. Feature flag không cần (node trung tính bị bỏ qua).

## 6. Rủi ro & spike
- Spike S-P06-1 (0,5 ngày, Opus + Imaging): tinh chỉnh λ, b và xác nhận cảm nhận thứ tự hợp thành `C_c ∘ F ∘ C_rgb ∘ P` trên ảnh G7 + preset `presets_vn.json`/`presets_cn.json`; đóng băng trước Beta (S8) đồng bộ `Q-P05-13`; chỉ ghi số liệu.
- Rủi ro sai lệch thứ tự topo `N08 → N09 → N10 → N10D → N11 → N12 → N13`: chỉ fuse N09 vào Color Mega-Pass cùng N11–N13 khi N10 và N10D đều trung tính (bỏ qua); khi N10 hoặc N10D bật, N09 chạy pass riêng trước N10 — test fused vs unfused ΔE00 < 0,05 (IMP-GPU-008).
- Π phụ thuộc DRT v1 (Q-P05-13 đã chốt đóng băng trước Beta S8 cùng `process_version` P13) ⇒ golden curve đóng băng sau khi DRT v1 chốt.
