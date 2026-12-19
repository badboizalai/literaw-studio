---
id: PLAN-P08
spec: SPEC-P08
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P08 Look/Profile LUT (N13)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.x Riêng tư / offline | ✓ | LUT chỉ đọc từ đĩa; không tải LUT từ mạng |
| 2.3 Ghi nguyên tử | ✓ | thư viện LUT: temp + rename, `index.json` ghi sau `.lutbin` |
| 4.1 Scene-linear, working Rec.2020 (DEC-019) | ✓ | LUT áp trong không gian mã hóa, giải ngược về working; ρ/s/r đi vòng (không clip ngầm) |
| 4.3 Preview ≈ export | ✓ | cùng LUT f32, cùng tetrahedral; CPU tham chiếu |
| 4.4 Bất định | ✓ | không phụ thuộc thứ tự luồng; phá hòa tetrahedral cố định |
| 8.1 Asset có license | ✓ | không đóng gói LUT bên thứ ba; built-in tự tạo |
| 9 Clean-room | ✓ | nguồn: Adobe Cube LUT Spec 1.0 (2013), Kasson et al. 1995 (tetrahedral), mô tả Hald CLUT công khai; không đọc mã RawTherapee/darktable/G'MIC (GPL) |
| 10 Hiệu năng | ✓ | §5 spec; Mega-Pass |
| 12.1 Lỗi thân thiện | ✓ | `common.error.lut_invalid`, toast `lut_missing` |

## 2. Thiết kế
### 2.1 Vị trí mã
- `crates/literaw-io/src/lut/{cube.rs, hald.rs, lutbin.rs}` — parse/write, không phụ thuộc GPU.
- `crates/literaw-color/src/lut.rs` — `Lut1d`, `Lut3d`, `tetra`, `resample`; `crates/literaw-color/src/skin.rs` — `protect_weight` (DEC-037).
- `crates/literaw-core/src/nodes/look/{mod.rs, encode.rs}` — N13 CPU; `crates/literaw-core/src/library/luts.rs` — thư viện.
- `crates/literaw-gpu/shaders/color/look.wgsl` — gộp vào Mega-Pass; `crates/literaw-gpu/src/lut_cache.rs` — LRU 4 texture.
- `crates/literaw-app/src/ipc/look.rs` (re-export `pub` trong `crates/literaw-app/src/ipc/commands.rs`, không dùng `#[specta::specta]` theo DEC-162) — IPC.

### 2.2 Luồng dữ liệu
```
x (working, sau N12) → encode(input_space) → (e, ctx{s, r, ρ | δ})
  → o = chain(film_sim, user_lut)(e)
  → ô = e + a(o − e); a>1 ⇒ clamp01
  → ô ← ô + (e − ô)·(P/100)·w_skin(x)
  → x' = decode(ô, ctx)
```
`a = 0` hoặc chuỗi rỗng ⇒ node `skipped` trong DAG (không đi Mega-Pass branch).

### 2.3 Parser `.cube` (REQ-P08-01, 02)
- Đọc theo dòng (giới hạn 1 024 B); bỏ BOM; tách token ASCII whitespace. Phần header: từ khóa trước dòng số đầu tiên. Từ khóa nhận biết (không phân biệt hoa thường? — **phân biệt** như đặc tả; chữ thường ⇒ lỗi `unknown_keyword`).
- `LUT_3D_INPUT_RANGE a b` ≡ `DOMAIN_MIN a a a / DOMAIN_MAX b b b` (cho 3D); `LUT_1D_INPUT_RANGE` tương tự cho 1D. Có cả DOMAIN và INPUT_RANGE ⇒ lỗi `conflicting_domain`.
- Số: `f32::from_str` (dạng thập phân/khoa học); NaN/Inf ⇒ lỗi `non_finite`. Cấp phát `Vec::with_capacity(min(khai báo, 129³))` sau khi kiểm tra kích thước.
- Thứ tự dữ liệu 3D: chỉ số `i = r + g·N + b·N²`.
- 1D + 3D: theo Resolve, dữ liệu 1D trước rồi 3D. Lỗi `reason` ∈ {`too_large`, `line_too_long`, `unknown_keyword`, `duplicate_keyword`, `size_out_of_range`, `count_mismatch`, `non_finite`, `bad_number`, `bad_domain`, `conflicting_domain`, `missing_size`}.

### 2.4 Hald (REQ-P08-03)
Giải mã PNG/TIFF bằng decoder có sẵn của P01/io (không thêm dependency). S = cạnh; tìm L nguyên với L³ = S (2..16). N = L². Pixel `i` ở (i mod S, i div S). Hald luôn `display_srgb`. Chuyển → `Lut3d{N}`; N > 65 (L ≥ 9 ⇒ N = 81…256) ⇒ resample về 65.

### 2.5 Tetrahedral (REQ-P08-05)
Với `p = clamp01((e − Dmin)/(Dmax − Dmin))·(N−1)`, `i = min(floor(p), N−2)`, `f = p − i`. Đỉnh `c000 = L[i]`, …; chọn tứ diện:
```
if fr ≥ fg: if fg ≥ fb: c000 + fr(c100−c000) + fg(c110−c100) + fb(c111−c110)
            elif fr ≥ fb: c000 + fr(c100−c000) + fb(c101−c100) + fg(c111−c101)
            else:         c000 + fb(c001−c000) + fr(c101−c001) + fg(c111−c101)
else:       if fb ≥ fg:   c000 + fb(c001−c000) + fg(c011−c001) + fr(c111−c011)
            elif fb ≥ fr: c000 + fg(c010−c000) + fb(c011−c010) + fr(c111−c011)
            else:         c000 + fg(c010−c000) + fr(c110−c010) + fb(c111−c110)
```
Tái tạo chính xác hàm affine (tính chất tứ diện). GPU dùng `textureLoad` (không lọc phần cứng) để CPU ≡ GPU. 1D: `p` tương tự, lerp từng kênh (với `Shaper3d` có `LUT_1D_INPUT_RANGE` riêng ≠ `[0, 1]`, shaper chuẩn hóa theo miền của `Lut1d` hoặc chạy qua bind group `LookParams` riêng để giữ struct uniform 64 B). Resample N>65: đánh giá tetrahedral LUT gốc tại lưới 65³ (DEC-060, Q-P08-01 đã chốt).

### 2.6 Mã hóa (REQ-P08-06, 07)
- `display_srgb`: dùng phần tuyến tính DRT v1 của `curvespace` (P06 Π) để có `y` (hiển thị tuyến tính Rec.2020) kèm `(s, r)` — lưu ý `curvespace::encode` (P06) trả `q = Ẽ(y)`, nên N13 lấy `y = Ẽ⁻¹(q)` hoặc gọi bước tuyến tính DRT trực tiếp để không áp OETF hai lần. Tiếp: `y₇ = M_2020→709 y` (ma trận P04); `y_c = clamp01(y₇)`; `ρ = y₇ − y_c`; `e = OETF_sRGB(y_c)`. Giải: `y' = M_709→2020 (EOTF(ô) + ρ)`, rồi `curvespace::decode(drt, Ẽ(y'), Residual{s, r})` (hoặc bước giải ngược tuyến tính tương đương). LUT đồng nhất ⇒ ô = e ⇒ y' = y chính xác (ρ trả lại) ⇒ x' = x.
- `display_rec709_g24`: như trên với OETF `y^(1/2,4)`.
- `scene_log_literaw`: log2 quanh 0,1845, 16 stop (−10…+6 EV); `δ_c = log2(max(x_c,2⁻²⁰)/0,1845) + 10 − 16·e_c` (phần vượt kẹp). Kênh x_c ≤ 0: e_c = 0, lưu `x_c` để trả lại: x'_c = 0,1845·2^(16ô_c −10) − 0,1845·2^(−10) + x_c (khi ô_c = 0 ⇒ x'_c = x_c). Dùng cho look nội bộ (film sim), không mặc định cho LUT nhập.

### 2.7 Amount + skin (REQ-P08-08…10)
`a ∈ [0, 2]`. `ô = e + a(o − e)`; `a > 1 ⇒ clamp01(ô)`. Skin: `w = protect_weight(x_in, mask)`, `ô ← ô + (e − ô)·k·w`, k = P/100. Khi `a = 0` ⇒ bỏ qua node (REQ-P08-08) — skin không có tác dụng.

`look.skin_protect_scope` (CHG-007, DEC-092): `lut` (mặc định, thiếu trường ⇒ `lut`) giữ công thức trên (REQ-P08-10); `color_stack` (REQ-P08-30) trộn ở không gian working về **đầu vào N11**: `x_out = x₁₃ + (x₁₁ − x₁₃)·k·w(x₁₁)`, k = P/100, `w` tính trên x₁₁. Mega-Pass SHALL giữ x₁₁ (giá trị trước N11) tới N13 khi scope = `color_stack`.

`protect_weight`: `x̂ = x·0,18/max(Y, 1e-6)` (Y = luma Rec.2020), XYZ_D65 = M x̂ → Bradford → D50 → Lab; `h = atan2(b, a)` độ ∈ [0, 360). `ss(e0,e1,t)` = smoothstep Hermite. `L_p = perceptual_luma(x)` (P06). Mask AI (M04) là texture tùy chọn; không có ⇒ 1. Lưu ý: dải raised-cosine đỉnh 48°, hai nửa không đối xứng (28° / 27°) đúng DEC-037 (20–75°).

### 2.8 Chuỗi film_sim → LUT (REQ-P08-11)
`o = L_user(dec_user→enc_user(L_film(e_film)))` — mỗi LUT có `input_space` riêng; giữa hai LUT giải về working rồi mã hóa lại (CPU tham chiếu; GPU cùng thứ tự). Amount/skin áp trên cặp (e₀, o_chain) trong không gian của **LUT đầu tiên**. Nếu input_space khác nhau, kết quả chuỗi được mã hóa lại về không gian đầu tiên.

### 2.9 Thư viện (REQ-P08-13)
`.lutbin`: magic `LRLUT\0\0\1`, u32 kind (1=1D, 3=3D, 4=1D+3D), u32 n1, u32 n3, f32 domain[12], u8 input_space, pad, dữ liệu f32 LE. id = `u_` + hex(blake3(.lutbin)[0..8]). `index.json` = mảng `LutRecord` (schema). Xóa: gỡ khỏi index, xóa tệp; preset tham chiếu ⇒ REQ-P08-12.

### 2.10 Writer (REQ-P08-14)
`TITLE`, `DOMAIN_MIN/MAX` (chỉ khi ≠ 0/1), `LUT_1D_SIZE`/`LUT_3D_SIZE`, số dạng shortest round-trip (`ryu`-tương đương của std `{}` cho f32), LF.

### 2.11 GPU & cache key
`LookParams` 64 B (contract). Texture 3D `rgba32float` N³, 1D shaper `array<f32>` (≤ 3×65 536). Cache key N13 = (lut_id, film_sim_id, amount, skin_protect, skin_protect_scope, mask_gen); `color_stack` ⇒ N13 phụ thuộc đầu vào N11 (dirty từ N11, CHG-007). Thay LUT ⇒ upload (≤ 20 ms) ngoài luồng render; frame dùng LUT cũ tới khi upload xong (không chớp đen).

## 3. Contracts
`contracts/lut_types.rs`, `contracts/look_uniforms.wgsl`, `contracts/lut_record.schema.json`. Kiểu Rust là nguồn (DEC-012); schema sinh bằng `gen-contracts` (T-F04-04).

## 4. Chiến lược kiểm thử
- Unit: parser (CUBE-SET + hỏng), Hald, tetrahedral (affine exact), encode/decode, Amount, `protect_weight` (TC-UNIT-PRESET-016…018, TC-UNIT-PRF-001…006).
- Fuzz: `cube_parse`, `hald_parse` 1 h (CI nightly, IMP-SEC-003).
- Tích hợp: chuỗi + LUT thiếu (TC-INT-PRF-001), thư viện (TC-INT-PRF-002), parity (TC-INT-PIPE-006, -019).
- Golden: G3 skin (TC-GOLD-PRF-001), G7 + LUT-SET (TC-GOLD-PRF-002). Tham chiếu độc lập colour-science chỉ ở dev/CI (Python, không đóng gói).
- Perf: TC-PERF-PRF-001.

## 5. Rollout
- Feature flag `look.lut` mặc định bật khi parity + golden xanh; LUT nhập được lưu trước khi flag bật (không mất dữ liệu).
- Không đổi schema params (P02 `params/2` đã có đủ `look.{lut_id, amount, skin_protect, film_sim, skin_protect_scope}` sau CHG-007).

## 6. Rủi ro & spike
- S-P08-1 (Opus, 0,5 ngày, hạng mục verification): đo ΔE resample 129→65 và xác minh VRAM trên GPU thật (Q-P08-01 đã chốt native tới 65³ theo DEC-060).
- Rủi ro: tetrahedral GPU với `textureLoad` 8 lần/pixel — đo ở Tier C; nếu > ngân sách, dùng LUT 33³ cho preview @L≥2 (export luôn native).
- Rủi ro: LUT kỳ vọng ảnh camera Rec.709 → kết quả khác ứng dụng khác (tài liệu hóa ở guide).
