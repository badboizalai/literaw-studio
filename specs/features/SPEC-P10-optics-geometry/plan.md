---
id: PLAN-P10
spec: SPEC-P10
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P10 Optics & Geometry (N02, N17)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 3 Hiệu năng | ✓ | một lần resample (DEC-046); ngân sách §5 spec |
| 4.1 Scene-linear | ✓ | N02 nhân trên CFA tuyến tính; N17 nội suy trong linear |
| 4.2 Golden + CPU≈GPU | ✓ | tham chiếu CPU cho N02/N17/`GeomMap`; cùng `GeomMap` (bilinear vs Lanczos-3, SSIM ≥ 0,98) |
| 4.3 Không clip ngầm | ✓ | giữ giá trị âm của Lanczos trong linear; biên ngoài nguồn kẹp biên + cờ `outOfBounds` |
| 4.4 Duyệt golden | ✓ | cập nhật baseline `SYN-GRID`/`SYN-CA` cần Imaging ký duyệt |
| 8.1 Asset/license | ✓ | DB lensfun CC-BY-SA tách thư mục + ghi công; không link LGPL ở 1.0 (DEC-057) |
| 9 Clean-room | ✓ | công thức từ tài liệu công khai lensfun; Lanczos, đồng nhất, D4 là kiến thức chuẩn; không đọc mã lensfun/RapidRAW/darktable |
| 10 Test-first | ✓ | toán lõi viết test trước (`TC-UNIT-OPT-*`, `TC-UNIT-GEO-*`); kết quả tất định (NFR-034, Newton số vòng cố định, không atomics) |
| 12.1 Lỗi thân thiện | ✓ | "không có profile" là thông tin; DB hỏng bỏ qua; không panic qua IPC |

## 2. Thiết kế
### 2.1 Vị trí mã
- `crates/literaw-core/src/optics/{mod.rs, db.rs, matcher.rs, models.rs, interp.rs, autoca.rs}` (chốt Q-P10-08; thêm `quick-xml` MIT vào `literaw-core` sau `cargo deny check`).
- `crates/literaw-core/src/geom/{mod.rs, frames.rs, map.rs, crop.rs, orientation.rs}`; `crates/literaw-core/src/nodes/{lens_vignette.rs, geometry.rs}` (gồm struct GPU `VignetteParamsGpu`/`WarpParamsGpu` theo tiền lệ `exposure.rs`).
- `crates/literaw-gpu/shaders/geom/{vignette.wgsl, warp.wgsl}` và `crates/literaw-gpu/src/nodes/geometry.rs`.
- `crates/literaw-app/src/ipc/geom.rs` (re-export `pub` command trong `crates/literaw-app/src/ipc/commands.rs` theo SPEC-F04 / DEC-162).

### 2.2 Khung tọa độ và chuẩn hóa
- **S**: lưới pixel nguồn (N04, chưa xoay), tâm pixel tại (i + ½, j + ½), kích thước W_S × H_S. Mọi node N00–N16 chạy trong S.
- **C**: khung khử méo, cùng kích thước với S. Bán kính chuẩn hóa `r = |p − c_S|/R_n`, với `R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / √(1 + a_cal²)` (nửa cạnh ngắn khung hiệu chuẩn, `a_cal` mặc định 1,5; bằng `(min(W_S, H_S)/2)·(cf_cam / cf_cal)` khi cùng tỉ lệ khung — chốt Q-P10-01, xác minh hộp đen tại spike S-P10-1). Distortion: điểm C bán kính `r_u` lấy mẫu S tại bán kính `r_d^s(r_u·s_auto)`.
- `s_auto`: hệ số ≤ 1 sao cho ảnh khung C đầy (mọi điểm biên C ánh xạ vào trong S): tìm nhị phân trên 256 điểm biên, 30 vòng.
- **O**: `Ω(C)` (D4); kích thước W_O × H_O (đổi chỗ khi xoay 90/270).
- **P**: `H(O)` (REQ-P10-10), cùng kích thước khung O.
- **V**: đầu ra cuối cùng sau crop (REQ-P10-11/12) và resize P12 (hệ số `out_scale`, gộp vào N17 theo DEC-046 / Q-P10-09; `WarpParams.out_size` mang kích thước đích cuối cùng).
- Ánh xạ thuận dùng khi render: `V → P (crop/θ, /out_scale) → O (H⁻¹) → C (Ω⁻¹) → S_c (D_c, TCA từng kênh)`.

### 2.3 Khớp lens (REQ-P10-02)
- Chuẩn hóa: lowercase, bỏ ký tự ngoài `[a-z0-9.]`, token hóa; tách token tiêu cự `\d+(-\d+)?mm` và khẩu độ `f/?\d+(\.\d+)?(-\d+(\.\d+)?)?`.
- Camera: khớp maker (bảng bí danh maker trong DB) + model (chuỗi chuẩn hóa bằng nhau) → mount(s) + crop factor; không tìm thấy ⇒ crop factor từ focal35/focal của EXIF.
- Điểm lens: `score = 0,5·J(token) + 0,2·[tiêu cự khớp] + 0,15·[khẩu độ khớp] + 0,15·[mount tương thích]` (J = Jaccard token tên); loại khi tiêu cự EXIF ngoài dải hoặc crop camera < 0,96·crop hiệu chuẩn. Chọn max ≥ 0,8; hai ứng viên cách nhau < 0,02 ⇒ không chọn. EXIF `LensModel` rỗng ⇒ chỉ khớp ống kính liền (máy compact) theo camera.
- Kết quả `LensMatch{profile_id, score, reason}` hiển thị UI.

### 2.4 Nội suy (REQ-P10-03)
- Distortion/TCA: các mốc `focal` sắp xếp; f trong [f_i, f_{i+1}] ⇒ hệ số = lerp theo `(f − f_i)/(f_{i+1} − f_i)`; cùng mô hình bắt buộc (khác mô hình ⇒ chọn mốc gần nhất).
- Vignetting: lưới (f, log2 N, 1/d); nội suy tuyến tính từng chiều có ≥ 2 mốc, chiều thiếu ⇒ gần nhất; d EXIF thiếu ⇒ 1/d = 0.

### 2.5 TCA tự động (REQ-P10-06)
L1 của N04 (sau WB as-shot), pixel có |∇G| ở top 2 % và không clip; với k ∈ [0,998; 1,002] bước 1e-5 (401 giá trị, tìm thô bước 1e-4 rồi tinh): `NCC(∇R(k·r), ∇G(r))` tối đa ⇒ k_R; tương tự k_B. Cache theo (source hash, impl). Profile có TCA ⇒ dùng profile.

### 2.6 Vignette N02 (REQ-P10-07)
Trên CFA: `r = |p − c_S| / R_n_vig` với `R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal)` (nửa đường chéo khung hiệu chuẩn — chốt Q-P10-01, xác minh tại S-P10-1); `g` như REQ; nhân mọi photosite (`lens.enable = false` hoặc `lens.vignette = 0` ⇒ bỏ qua N02). Áp trước demosaic để mặt nạ clip P03 dùng giá trị trước gain? — **Không**: mặt nạ clip P03 dựa trên giá trị thô N01, N02 không đổi mặt nạ (g chỉ tăng độ sáng góc; clip vẫn đánh dấu theo thô).

### 2.7 D4 (REQ-P10-08)
Biểu diễn `Orientation{m: [[i8;2];2]}` ma trận ±1 hoán vị; EXIF 1..8 → ma trận theo đặc tả TIFF/EXIF (1 = đồng nhất, 2 = lật ngang, 3 = 180, 4 = lật dọc, 5 = chuyển vị, 6 = xoay 90 CW, 7 = chuyển vị ngược, 8 = xoay 270 CW). Hợp `Ω = F^{flip_h}·R_rot·E`. `rotate_crop(crop, Ω_old, Ω_new)`: đổi 4 góc crop qua `Ω_new·Ω_old⁻¹` trên khung chuẩn hóa, lấy hình chữ nhật mới; θ đổi dấu khi định thức đổi dấu (lật).

### 2.8 Phối cảnh (REQ-P10-10)
`K = [[f,0,0],[0,f,0],[0,0,1]]` trên tọa độ gốc tại tâm khung O; `R_x(α)`, `R_y(β)`, `R_z(ψ)` chuẩn; `S_σ = diag(σ, σ, 1)`. Sau khi dựng `H`, chuẩn hóa `H[2][2] = 1`. Nghịch `H⁻¹` tính một lần (f64) rồi đưa f32 vào uniform. Điểm có `w ≤ 1e-3` ⇒ không hợp lệ (kẹp biên + cờ).

### 2.9 Crop & fit (REQ-P10-11…13)
- Kích thước đầu ra: REQ-P10-12; `original` = W_O:H_O rút gọn.
- `fit_crop`: cho tỉ lệ ρ và θ, tìm nhị phân hệ số co `t ∈ (0, 1]` của hình chữ nhật tâm c (tâm hiện tại; nếu tâm không hợp lệ ⇒ tâm ảnh) sao cho 4 cạnh (mỗi cạnh 64 điểm) ánh xạ V→S đều trong S (sai số 0,5 px); sau đó dịch tâm (gradient theo 4 hướng) nếu còn vướng. Khi "Giới hạn trong ảnh" bật, thay đổi tham số nguồn và `geometry.crop` mới gửi trong cùng một patch nguyên tử kèm `coalesce_key` (1 bước undo SPEC-P13, chốt Q-P10-07).
- Vùng không hợp lệ: ngoài [0, W_S] × [0, H_S] hoặc w ≤ 1e-3.

### 2.10 Nghịch S→V (REQ-P10-15)
Distortion nghịch: Newton trên `g(r_u) = r_d^s(r_u s_auto) − r_d*`, khởi tạo `r_u = r_d*`, đạo hàm giải tích; ≤ 8 vòng; không hội tụ (đạo hàm ≤ 0 — vùng gập của ptlens) ⇒ điểm không hợp lệ. TCA nghịch theo kênh G (tham chiếu). Đồng nhất: `H`. D4: chuyển vị nghịch. Crop/θ: nghịch affine.

### 2.11 Lấy mẫu (REQ-P10-17)
- Preview: bilinear (`textureSampleLevel` không dùng — tự nội suy bằng `textureLoad` để CPU ≡ GPU).
- Export: Lanczos-3 tách không được (ánh xạ phi tuyến) ⇒ 2D trực tiếp với bán kính `3·max(1, 1/λ)` (λ = giá trị kỳ dị nhỏ nhất Jacobian V→S, xấp xỉ sai phân); trọng số `L(dx/max(1,1/λ))·L(dy/…)`, chuẩn hóa tổng; giá trị âm giữ (không kẹp — Hiến chương 4.1). Ba kênh lấy mẫu tại ba điểm khi TCA bật.
- Giới hạn bán kính 12 px (downscale > 4× ⇒ P12 giảm trước bằng pyramid L tương ứng, DEC-046 / Q-P10-09).

### 2.12 Uniform & cache key
`WarpParams` 192 B, `VignetteParams` 48 B (contract). Cache: N02 key `(input, profile_id, coeffs hash, vignette)`; N17 không cache (none). `GeomMap` dựng lại khi `lens.*`/`geometry.*`/orientation/kích thước đổi (≤ 0,1 ms).

## 3. Contracts
`contracts/geom_types.rs`, `contracts/geom_uniforms.wgsl`, `contracts/geom_ipc.schema.json`.

## 4. Chiến lược kiểm thử
- Unit: DB/fuzz (TC-UNIT-OPT-001), mô hình/nội suy (TC-UNIT-OPT-002), vignette (TC-UNIT-OPT-003), D4 (TC-UNIT-GEO-001), hình học (TC-UNIT-GEO-002), fit_crop (TC-UNIT-GEO-003), round-trip/bbox (TC-UNIT-GEO-004), đường kẻ (TC-UNIT-GEO-005).
- Tham chiếu độc lập: Python (numpy) cài đặt công thức từ spec (không dùng lensfun); tùy chọn đối chiếu hộp đen với ảnh lưới chụp thật (Q-P10-01).
- Tích hợp: LENS-SET (TC-INT-OPT-001), parity/tile (TC-INT-GEO-001, TC-INT-PIPE-009).
- Golden: SYN-CA + G4 (TC-GOLD-OPT-001), SYN-GRID (TC-GOLD-GEO-001).
- Perf: TC-PERF-GEO-001.

## 5. Rollout
- S5 (IMP-GPU-014): D4 + crop + straighten + GeomMap (stub lens = đồng nhất) — mở khóa P05/P07/P11 (T-P10-08).
- S6: DB + matcher + distortion/vignette; TCA profile + auto (CHG-005 đã áp).
- v1: phối cảnh (cờ `geom.perspective`).

## 6. Rủi ro & spike
- S-P10-1 (`T-P10-18`, Opus, 1 ngày): xác minh hộp đen quy ước chuẩn hóa bán kính `R_n`/`R_n_vig` của DB lensfun bằng tài liệu công khai + 5 ống kính chụp lưới thật (Q-P10-01, `verification.md` `V-P10-Q01`), hoàn thành trước khi chốt `T-P10-07`.
- Rủi ro: Lanczos 2D trên GPU Tier C với TCA (3 × 36 mẫu) vượt ngân sách ⇒ dùng bán kính 2 (Lanczos-2) cho Tier C export với cảnh báo chất lượng — cần duyệt.
- Rủi ro: ptlens gập (đạo hàm âm) ở rìa với s = 2 ⇒ đánh dấu không hợp lệ, fit_crop loại.
