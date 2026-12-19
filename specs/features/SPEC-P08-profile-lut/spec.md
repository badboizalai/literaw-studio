---
id: SPEC-P08
title: Look/Profile LUT — parser .cube 1D/3D + Hald CLUT, thư viện LUT, nội suy tetrahedral CPU/GPU, Amount 0–200, bảo vệ da DEC-037, khung film sim (N13)
status: Approved
version: 0.3
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C) · Legal (C — license LUT/asset) · Trend Curator (C)
refs:
  fr: [FR-047, FR-048, FR-127, FR-046, FR-045]
  us: [US-044, US-030, US-029]
  nfr: [NFR-037, NFR-004, NFR-032, NFR-034, NFR-038]
  br: [BR-003, BR-007]
  adr: [ADR-005]
  dec: [DEC-019, DEC-023, DEC-028, DEC-037, DEC-038, DEC-058, DEC-060, DEC-092, DEC-132, DEC-154, DEC-162]
  imp: [IMP-COL-004, IMP-GPU-012, IMP-COL-007, IMP-SEC-003]
  depends: ["SPEC-P02 (params look.*; N13)", "SPEC-P04 (ma trận Rec.2020/Rec.709, OETF, Lab/Bradford, MT-1, Mega-Pass)", "SPEC-P05 (DRT v1)", "SPEC-P06 (curvespace Π, perceptual_luma)", "SPEC-F04 (IPC, lỗi)", "SPEC-M04 (mask da AI — tùy chọn)"]
---
# SPEC-P08 — Look/Profile LUT (N13)

> Thuật ngữ: Concept Clarity §2 (working = **linear Rec.2020**, DEC-019). Node theo SPEC-P02: **N13** Look/Profile LUT (`look.{lut_id, amount, skin_protect, film_sim, skin_protect_scope}`), point-op trong Mega-Pass. Camera profile/DCP (`profile.*`, N06, FR-045) thuộc **SPEC-P04**; P08 là lớp **look sáng tạo / khung film sim** sau grading. Dải da: **DEC-037** — (2) dải bảo vệ Lab D50 h_ab 20–75°, raised-cosine đỉnh 48°, nhân mask da AI khi có — **P08 là chủ sở hữu hàm trọng số này** (`literaw_color::skin::protect_weight`, DEC-058). DEC-038 (ColorChecker ΔE00 mean ≤ 3, max ≤ 6) là cổng của P04: P08 phải không làm đổi kết quả đó khi không có LUT. Clean-room: định dạng `.cube` theo tài liệu công khai "Cube LUT Specification 1.0" (Adobe, 2013) + biến thể `LUT_*_INPUT_RANGE` (tài liệu Resolve công khai); Hald CLUT theo mô tả công khai (Eskil Steenberg; trang Hald CLUT của RawPedia/G'MIC — chỉ mô tả định dạng, không dùng mã/LUT GPL); nội suy tetrahedral theo Kasson et al. 1995. Không đóng gói LUT bên thứ ba (01_OSS §LUT: chưa có bộ permissive đã xác minh).

## 1. Bối cảnh & mục tiêu
Người dùng VN/CN mua/tải LUT `.cube` và preset kèm LUT (US-044, FR-127); film sim (FR-046, v1) và "profile" look được dựng từ LUT (03_COLOR §3–4). Mục tiêu:
1. Đọc `.cube` 1D/3D (2–129 điểm 3D) và Hald CLUT ảnh, an toàn với file hỏng (fuzz, NFR-032).
2. Áp LUT đúng không gian LUT kỳ vọng (mặc định sRGB hiển thị) **mà không phá scene-linear**: đi qua DRT v1 + sRGB, giải ngược, phần ngoài gamut đi vòng (không clip ngầm).
3. Tetrahedral CPU ≡ GPU (NFR-037 ΔE ≤ 0,5; IMP-GPU-012 ≤ 0,1), LUT 33³ ≤ 10 ms/24MP (FR-047).
4. Amount 0 = ảnh gốc, 100 = LUT, 200 = ngoại suy có kẹp (FR-048, BR-003).
5. Bảo vệ da theo DEC-037 để look mạnh (teal-orange) không làm da xám/xanh (03_COLOR §4.1).

## 2. Phạm vi
- Trong phạm vi:
  - `literaw-io::lut::{cube, hald}` (parser + writer `.cube`), `literaw-color::lut` (tetrahedral/1D CPU, resample), `literaw-color::skin::protect_weight` (DEC-037), `literaw-core::nodes::look` (N13 CPU) + WGSL `color/look.wgsl`.
  - Thư viện LUT người dùng: nhập từ file/bytes, khử trùng lặp theo nội dung, danh mục, xóa, xuất `.cube`; IPC tương ứng.
  - Không gian đầu vào LUT: `display_srgb` (mặc định), `display_rec709_g24`, `scene_log_literaw` (cho look/film sim nội bộ).
  - Khung **film sim/look nội bộ**: `look.film_sim` trỏ tới bản ghi LUT dựng sẵn (`b_*`); chuỗi áp film_sim → lut_id.
- **Ngoài phạm vi (Out of scope):**
  - Nội dung film sim/look (IMP-COL-007, FR-046 v1), profile Standard/Vivid/Portrait theo hãng (FR-045 nội dung — IMP-COL-006), DCP/camera profile (P04).
  - Không gian log của hãng (S-Log3, F-Log, LogC…) cho LUT nhập — hoãn v1.x (đã chốt Q-P08-03); LUT xuất/bake look (`.cube` export từ chỉnh sửa) — v1.
  - Đóng gói LUT vào preset/pack (`.literaw-pack`, FR-126/FR-127 phần đóng gói) — SPEC-L01/L04; P08 chỉ cung cấp nhập từ bytes + id nội dung.
  - Grain/halation của film sim (SPEC-L03, Q-P02-11).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P08-01 | Event | WHEN nhập tệp `.cube`, parser SHALL chấp nhận: `TITLE "…"`, `LUT_1D_SIZE N` (2 ≤ N ≤ 65 536), `LUT_3D_SIZE N` (2 ≤ N ≤ 129), `DOMAIN_MIN r g b`, `DOMAIN_MAX r g b`, `LUT_1D_INPUT_RANGE a b`, `LUT_3D_INPUT_RANGE a b`, dòng chú thích `#`, dòng trống, CRLF/LF, BOM UTF-8; dữ liệu 3 số thực mỗi dòng theo thứ tự R nhanh nhất rồi G rồi B; tệp có cả 1D và 3D ⇒ 1D (shaper) áp trước 3D. | FR-047, TC-UNIT-PRESET-016 |
| REQ-P08-02 | Unwanted | IF tệp > 64 MiB, dòng > 1 024 byte, từ khóa lặp/không biết ngoài vùng dữ liệu, số dòng dữ liệu ≠ N (1D) hoặc N³ (3D), giá trị NaN/Inf/không parse được, `DOMAIN_MIN ≥ DOMAIN_MAX`, hoặc kích thước ngoài giới hạn THEN parser SHALL trả `E_INVALID_ARG{path:"lut", reason, line?}` (`messageKey: "common.error.invalid_arg"` theo DEC-154; UI ánh xạ theo `params.path = "lut"` sang thông điệp miền `common.error.lut_invalid`), không panic, không cấp phát > 4 × kích thước khai báo; parser SHALL có fuzz target `cube_parse`. | NFR-032, TC-UNIT-PRESET-017, IMP-SEC-003, DEC-154 |
| REQ-P08-03 | Event | WHEN nhập Hald CLUT (PNG/TIFF 8/16-bit RGB), hệ thống SHALL yêu cầu ảnh vuông cạnh S = L³ với 2 ≤ L ≤ 16, dựng LUT 3D N = L² với ô (r, g, b) = pixel chỉ số `i = r + g·N + b·N²` (hàng-trước, `x = i mod S`, `y = i div S`), giá trị chia cho max mã (255/65 535), không gian `display_srgb`; IF ảnh không thỏa THEN trả `E_INVALID_ARG{path:"hald", reason}` (`messageKey: "common.error.invalid_arg"`, UI ánh xạ sang `common.error.hald_invalid`). | FR-047, plan §2.4, DEC-154 |
| REQ-P08-04 | Ubiquitous | LUT 3D N > 65 SHALL được lấy mẫu lại về 65³ bằng đánh giá tetrahedral của LUT gốc; N ≤ 65 lưu nguyên (bỏ cache `.lut33`, DEC-060); dữ liệu lưu f32 (GPU `rgba32float`), không lượng tử hóa f16. | IMP-COL-004, FR-047, DEC-060 |
| REQ-P08-05 | Ubiquitous | Nội suy 3D SHALL là tetrahedral (6 tứ diện theo thứ tự phần lẻ f_r, f_g, f_b, so sánh `≥` theo thứ tự cố định r>g>b để phá hòa), tọa độ `p = clamp((e − D_min)/(D_max − D_min), 0, 1)·(N − 1)`; 1D SHALL nội suy tuyến tính từng kênh; LUT đồng nhất SHALL tái tạo đầu vào chính xác (≤ 1e-6) và CPU vs GPU SHALL lệch ≤ 1e-5 mỗi kênh. | FR-047, NFR-037, TC-UNIT-PRESET-018 |
| REQ-P08-06 | Ubiquitous | Với `input_space = display_srgb` (và `display_rec709_g24` với OETF γ 2,4), N13 SHALL: (1) chuyển từ working sang hiển thị tuyến tính Rec.2020 `y` kèm `(s, r)` bằng bước DRT v1 của `curvespace` (SPEC-P06: `y = Ẽ⁻¹(q)` với `(q, s, r) = curvespace::encode(x)`, hoặc phần tuyến tính tương đương không áp OETF hai lần); (2) `y₇ = M_2020→709·y`, `y_c = clamp(y₇, 0, 1)`, `ρ = y₇ − y_c`; (3) `e = OETF(y_c)`; (4) `o = LUT(e)`; (5) Amount + skin (REQ-P08-08, -10) cho `ô`; (6) `y' = M_709→2020·(EOTF(ô) + ρ)`; (7) giải ngược `curvespace::decode(Ẽ(y'), s, r)` (hoặc phần tuyến tính tương đương). LUT đồng nhất SHALL cho x' = x (sai số tương đối ≤ 1e-4). | 03_COLOR §4, BR-007, Hiến chương 4.3 |
| REQ-P08-07 | Ubiquitous | Với `input_space = scene_log_literaw`, mã hóa SHALL là `e_c = clamp((log2(max(x_c, 2⁻²⁰)/0,1845) + 10)/16, 0, 1)` từng kênh working, phần vượt kẹp `δ_c` (EV) SHALL được cộng lại sau giải mã `x'_c = 0,1845·2^(16ô_c − 10 + δ_c)`; x_c ≤ 0 SHALL giữ nguyên phần ≤ 0 (cộng lại tuyến tính). | 03_COLOR §3 (log-encoded LUT), plan §2.6 |
| REQ-P08-08 | Ubiquitous | Amount a = `look.amount`/100 SHALL áp trong không gian mã hóa: `ô = e + a·(o − e)`; a > 1 ⇒ kẹp `ô ∈ [0, 1]`; a = 0 hoặc không có LUT ⇒ N13 bị **bỏ qua** (ảnh gốc, bit-identical); a = 1 ⇒ đúng LUT. | FR-048, BR-003 |
| REQ-P08-09 | Ubiquitous | Hàm `protect_weight(x, mask_ai)` SHALL theo DEC-037: chuẩn hóa x về Y = 0,18 (chỉ phụ thuộc sắc độ), XYZ D65 → Bradford D50 → CIELAB; `w_h = ½(1 − cos(π(h − 20)/28))` với h ∈ [20°, 48°], `½(1 + cos(π(h − 48)/27))` với h ∈ [48°, 75°], 0 ngoài; `w_C = ss(4, 8, C*)·(1 − ss(45, 60, C*))`; `w_L = ss(0,05; 0,12; L_p)·(1 − ss(0,97; 1,0; L_p))`; `w = w_h·w_C·w_L·(mask_ai ?? 1)`; Y ≤ 1e-6 ⇒ 0. | DEC-037, 03_COLOR §4.1 |
| REQ-P08-10 | State | WHILE `look.skin_protect_scope = lut` (mặc định) ∧ `look.skin_protect = P > 0`, N13 SHALL trộn `ô ← ô + (e − ô)·(P/100)·w(x)` (w tính trên **đầu vào N13**); trên G3 với LUT teal-orange mạnh và P = 60, pixel trong mục tiêu DEC-037(1) SHALL có Δh_ab ≤ 8° và giảm Δh ≥ 50 % so với P = 0. | 03_COLOR §4.1/§6, IMP-GPU-012, BR-013 |
| REQ-P08-11 | Event | WHEN `look.film_sim` và/hoặc `look.lut_id` khác null, N13 SHALL áp chuỗi: film_sim (bản ghi dựng sẵn `b_*`, 100 %) → LUT người dùng; Amount và skin_protect SHALL tính trên **kết quả cả chuỗi** so với đầu vào N13. | FR-046, 02_PIPELINE N13, Q-P08-02 |
| REQ-P08-12 | Unwanted | IF `lut_id`/`film_sim` không tìm thấy trong thư viện (đã xóa, preset từ máy khác) THEN N13 SHALL bỏ qua phần đó (passthrough), phát `dev://degraded{sessionId, reason:"lut_missing", path}` (với `path` là JSON Pointer `"/look/lut_id"` hoặc `"/look/film_sim"`, không chứa đường dẫn OS — Hiến chương 1.4) một lần mỗi session/id, UI hiện toast `edit.profile.lut_missing`; params không bị sửa. | Hiến chương 12.1, FR-127, DEC-028 |
| REQ-P08-13 | Event | WHEN nhập LUT (file/bytes), thư viện SHALL lưu bản chuẩn hóa `.lutbin` (header + f32) và bản gốc, id = `u_` + 16 hex đầu của blake3(dữ liệu chuẩn hóa) (khớp pattern P02 `^[a-z0-9_]{1,64}…$`), cùng nội dung ⇒ cùng id (không nhân bản); ghi nguyên tử (temp + rename). | FR-047, FR-127, Hiến chương 2.3 |
| REQ-P08-14 | Ubiquitous | Writer `.cube` SHALL ghi số f32 dạng shortest round-trip; `parse(write(L)) = L` bit-identical; Hald → `.cube` → áp SHALL bằng áp Hald trực tiếp (≤ 1e-6). | spec map P08 "Round-trip" |
| REQ-P08-15 | Ubiquitous | N13 SHALL có tham chiếu CPU; GPU vs CPU (MT-1) ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter) và ≤ 0,5 cho NFR-037; LUT đồng nhất qua toàn pipeline max ΔE00 ≤ 0,2; áp LUT so tham chiếu độc lập (colour-science, dev-only) trên G7 ΔE00 mean ≤ 0,1, max < 0,5; golden LUT mean ≤ 0,05, p95 ≤ 0,15, SSIM ≥ 0,999; không có LUT ⇒ ColorChecker (DEC-038) không đổi. | FR-047, NFR-037, IMP-GPU-012, TC-INT-PIPE-006 |
| REQ-P08-16 | Unwanted | IF đầu vào N13 có NaN/±Inf THEN coi = 0; giá trị LUT ngoài [0, 1] (LUT HDR) SHALL được giữ (không kẹp) trước bước giải mã; đầu ra SHALL hữu hạn. | TC-INT-PIPE-019 |
| REQ-P08-30 | State | WHILE `look.skin_protect_scope = color_stack` ∧ `look.skin_protect = P > 0`, N13 SHALL trộn về **đầu vào N11**: `x_out = x₁₃ + (x₁₁ − x₁₃)·(P/100)·w(x₁₁)` với `w` = `protect_weight` (REQ-P08-09; DEC-037/058) tính trên x₁₁; phần trộn theo REQ-P08-10 (không gian mã hóa LUT) SHALL không áp thêm. Cache key N13 SHALL gồm `skin_protect_scope`; ở `color_stack` N13 phụ thuộc đầu vào N11 (dirty từ N11). | DEC-092, CHG-007 |
| REQ-P08-17 | State | WHILE người dùng kéo Amount/skin_protect hoặc đổi LUT, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C); N13 với LUT 33³ SHALL ≤ 10 ms @L0 24MP Tier B (FR-047) và ≤ 1 ms @L2; nhập `.cube` 65³ SHALL ≤ 200 ms (luồng nền) và upload GPU ≤ 20 ms. | FR-047, NFR-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P08-01** (REQ-P08-01, 02) — Given bộ CUBE-SET (≥ 30 tệp tổng hợp: 1D/3D, N = 2/17/33/65/129, DOMAIN, INPUT_RANGE, CRLF, BOM, chú thích, 1D+3D) + 40 tệp hỏng, When parse, Then tệp hợp lệ đúng kích thước/giá trị; tệp hỏng ⇒ `E_INVALID_ARG` đúng `reason`/`line`; fuzz `cube_parse` 1 h không crash/OOM.
  - Kiểm chứng: TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001
- **AC-P08-02** (REQ-P08-03, 14) — Given Hald đồng nhất L = 4, 8, 12 (PNG 8/16-bit) và Hald hỏng (không vuông, S ≠ L³), When nhập, Then N = 16/64/144→65; áp Hald ≡ áp `.cube` chuyển đổi (≤ 1e-6); hỏng ⇒ lỗi `hald`; `parse(write(L))` bit-identical cho 100 LUT ngẫu nhiên.
  - Kiểm chứng: TC-UNIT-PRF-002
- **AC-P08-03** (REQ-P08-04, 05) — Given LUT đồng nhất N ∈ {2, 17, 33, 65, 129} và 10³ LUT ngẫu nhiên, When tra 10⁵ điểm, Then đồng nhất ≤ 1e-6; CPU vs GPU ≤ 1e-5; hàm tuyến tính bất kỳ (ma trận 3×3 + offset) được tái tạo ≤ 1e-6; resample 129 → 65 lệch ≤ 1e-3 so tra trực tiếp trên LUT trơn.
  - Kiểm chứng: TC-UNIT-PRESET-018, TC-UNIT-PRF-003
- **AC-P08-04** (REQ-P08-06, 07) — Given lưới 33³ working ∈ [−2⁻⁴, 2⁸] + màu ngoài sRGB (laser Rec.2020), When N13 với LUT đồng nhất ở 3 input_space, Then |x' − x|/max(|x|, 2⁻¹⁰) ≤ 1e-4; phần ngoài gamut sRGB giữ (ρ đi vòng); Given LUT "đảo kênh R↔B" tổng hợp, Then màu trong gamut sRGB hiển thị đúng phép đảo sau N18 (ΔE00 ≤ 0,2).
  - Kiểm chứng: TC-UNIT-PRF-004
- **AC-P08-05** (REQ-P08-08) — Given LUT bất kỳ, When amount 0 / 100 / 50 / 200, Then 0 ⇒ node skipped (hash = đầu vào); 100 ⇒ ô = o; 50 ⇒ trung điểm trong không gian mã hóa (± 1e-6); 200 ⇒ ô ∈ [0, 1].
  - Kiểm chứng: TC-UNIT-PRF-005
- **AC-P08-06** (REQ-P08-09) — Given patch Lab h_ab 0…360 (bước 0,5°), C* 2…70, L_p 0…1, When `protect_weight`, Then w = 1 tại (48°, C* 20, L_p 0,5), w = 0 khi h ∉ [20°, 75°] hoặc C* < 4, liên tục (|Δw| < 0,02 mỗi 0,5°); nhân phơi sáng ×16 ⇒ w đổi chỉ qua w_L; mask_ai = 0 ⇒ w = 0.
  - Kiểm chứng: TC-UNIT-PRF-006
- **AC-P08-07** (REQ-P08-10) — Given G3 (30 chân dung, mask da tham chiếu) + LUT tổng hợp "teal-orange mạnh" (SYN-LOOK), When skin_protect 0 / 60 / 100, Then với pixel trong mục tiêu DEC-037(1): Δh_ab ≤ 8° ở 60 và ≤ 1° ở 100 (vùng w ≥ 0,99); Δh giảm ≥ 50 % so với 0; nền (w = 0) bit-identical giữa các mức.
  - Kiểm chứng: TC-GOLD-PRF-001
- **AC-P08-12** (REQ-P08-30) — Given G3 (30 chân dung, mask da tham chiếu) + preset HSL/grading mạnh + LUT teal-orange (SYN-LOOK), `look.skin_protect_scope = color_stack`, When skin_protect 0 / 60 / 100, Then với pixel trong mục tiêu DEC-037(1): Δh_ab ≤ 8° ở 60 (so đầu vào N11); nền (w = 0) bit-identical giữa các mức; đổi `skin_protect_scope` ⇒ cache key N13 khác; `lut` (mặc định) cho kết quả bit-identical với AC-P08-07.
  - Kiểm chứng: TC-GOLD-PRF-001 (mở rộng cho `color_stack`), TC-UNIT-PARAM-008, TC-UNIT-PRF-008
- **AC-P08-08** (REQ-P08-11, 12) — Given film_sim `b_test_neg` + lut_id `u_…`, When render, Then kết quả = áp tuần tự (CPU tham chiếu ± 1e-6) với Amount trên cả chuỗi; Given lut_id không tồn tại, Then passthrough, 1 event `dev://degraded{sessionId, reason:"lut_missing", path:"/look/lut_id"}`, params không đổi.
  - Kiểm chứng: TC-INT-PRF-001
- **AC-P08-09** (REQ-P08-13) — Given cùng LUT nhập 2 lần (tên khác) và qua bytes của preset, When nhập, Then cùng id, 1 bản ghi; id khớp pattern P02; kill tiến trình giữa lúc ghi ⇒ không có `.lutbin` hỏng (tệp tạm bị dọn).
  - Kiểm chứng: TC-INT-PRF-002
- **AC-P08-10** (REQ-P08-15, 16) — Given G1 + G7 + 10 ảnh G2/G4 × LUT-SET (đồng nhất, 5 LUT tổng hợp sáng tạo, 1 LUT HDR giá trị 1,5), When GPU (dgpu, igpu, software) vs CPU, Then ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (× adapter); đồng nhất toàn pipeline max ≤ 0,2; so colour-science (8/16-bit sRGB) mean ≤ 0,1, max < 0,5; hồi quy golden LUT mean ≤ 0,05, p95 ≤ 0,15, SSIM ≥ 0,999; 0 NaN; SYN-CC không LUT: ΔE00 vs P04 baseline ≤ 0,05.
  - Kiểm chứng: TC-INT-PIPE-006, TC-INT-PIPE-019, TC-GOLD-PRF-002
- **AC-P08-11** (REQ-P08-17) — Given Tier A/B/C, When N13 LUT 33³/65³ @L0 24MP và @L2, kéo Amount 60 Hz 5 s, nhập 65³, Then ≤ ngân sách §5; hồi quy > 10 % chặn merge.
  - Kiểm chứng: TC-PERF-PRF-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| N13 LUT 33³ @L0 24MP | ≤ 4 ms (A) · ≤ 10 ms (B, FR-047) · ≤ 40 ms (C) | criterion | TC-PERF-PRF-001 |
| N13 @L2 (trong Mega-Pass) | ≤ 0,4 / 1 / 4 ms | criterion | TC-PERF-PRF-001 |
| Kéo Amount/skin_protect → frame | p95 ≤ 16 / 33 / 60 ms | e2e (NFR-004) | TC-PERF-PRF-001 |
| Nhập `.cube` 65³ (parse + chuẩn hóa + ghi) | ≤ 200 ms (luồng nền) | criterion | TC-PERF-PRF-001 |
| Upload LUT 65³ lên GPU | ≤ 20 ms | criterion | TC-PERF-PRF-001 |
| VRAM | 65³ × 16 B = 4,4 MB/LUT; cache GPU tối đa 4 LUT (LRU) ≤ 18 MB | wgpu counter | TC-PERF-PRF-001 |
| CPU vs GPU | ≤ 1e-5/kênh; MT-1 mean ≤ 0,1, p95 ≤ 0,5 | parity | TC-INT-PIPE-006 |
| Golden LUT | mean ≤ 0,05 · p95 ≤ 0,15 · SSIM ≥ 0,999; da Δh ≤ 8° (skin_protect 60) | golden | TC-GOLD-PRF-001, TC-GOLD-PRF-002 |

## 6. UX, i18n, tooltip, hướng dẫn
- Key có sẵn: `edit.profile.lut`, `edit.profile.lut_amount`, `edit.hsl.skin_protect` (P02 ánh xạ `look.skin_protect` → key này; nội dung `locales/{vi,en}.json` đã mô tả "khi áp preset hoặc LUT", T-P08-15 bỏ ví dụ tên thương hiệu theo DEC-096 và cập nhật mô tả `skin_protect_scope`).
- Key **mới** (4 trường vi/en, bổ sung ở T-P08-15): `edit.profile.film_sim`, `edit.hsl.skin_protect_scope` (cả hai nằm trong bảng key chờ P02 `path-to-node.md` §3), `edit.profile.lut_import`, `edit.profile.lut_remove`, `edit.profile.lut_input_space` (+ option `display_srgb`, `display_rec709_g24`), `edit.profile.lut_missing` (toast), `common.error.lut_invalid`, `common.error.hald_invalid` (thông điệp lỗi miền trên UI khi `E_INVALID_ARG` mang `params.path = "lut" | "hald"`).
- Tooltip đề xuất (vi) `edit.profile.lut_amount`: "0 = ảnh gốc, 100 = Look/LUT đầy đủ, trên 100 = đậm hơn (có giới hạn). Không đổi các chỉnh sửa khác."
- Hành vi: kéo-thả `.cube`/Hald vào panel = nhập; tên hiển thị = `TITLE` hoặc tên tệp (không dịch); LUT người dùng không được nhúng vào preset chia sẻ trừ khi người dùng xác nhận (L01).
- Guide: `05-look-va-lut#nhap-lut`, `#bao-ve-da` (đề xuất).
- A11y: danh sách LUT điều hướng bằng bàn phím; Amount như slider chuẩn.

## 7. Dữ liệu & hợp đồng
- `contracts/lut_types.rs` — `Lut1d`, `Lut3d`, `CubeFile`, `LutInputSpace`, `LutRecord`, `LutLibrary`, `cube::{parse, write}`, `hald::from_image`, `tetra`, `skin::protect_weight`, `LookResolved`, struct GPU; tái dùng `literaw_core::params::SkinProtectScope` (không định nghĩa trùng).
- `contracts/look_uniforms.wgsl` — `LookParams` (64 B), binding `texture_3d<f32>` (rgba32float) + `array<f32>` 1D, hàm `look_apply`, `look_skin_color_stack`, `tetra_lookup`, `protect_weight`.
- `contracts/lut_record.schema.json` — `LutRecord` (thư viện `luts/index.json`) + header `.lutbin`.
- **Không thêm trường `DevelopParams`** (`look.*` của P02 `params/2` đã có đủ `lut_id`, `amount`, `skin_protect`, `film_sim`, `skin_protect_scope`). `input_space` thuộc **bản ghi LUT**, không thuộc params.
- Lưu trữ: `%APPDATA%/LiteRAW/luts/{index.json, <id>.lutbin, <id>.src}` (lấy qua `AppPaths`, DEC-132; tương đồng DCP P04 và preset L01); built-in `resources/looks/<id>.lutbin` (chỉ asset có license trong manifest — Hiến chương 8.1).
- IPC mới (SPEC-F04, đặt `pub` trong `crates/literaw-app/src/ipc/commands.rs`, không dùng `#[specta::specta]` theo DEC-162; đồng bộ `05_API_CONTRACTS.md` §8 khi hiện thực T-P08-12): `look_import_lut(path, inputSpace?) -> LutRecord`, `look_import_lut_bytes(bytes, name, inputSpace?) -> LutRecord` (dữ liệu nhị phân qua kênh/request thô, không base64 — REQ-F04-12), `look_list() -> LutRecord[]`, `look_remove(id)`, `look_export_cube(id, path)`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P06 `curvespace` (T-P06-02), P05 DRT, P04 ma trận/OETF/Lab (T-P04-01, T-P04-05), Mega-Pass (T-P04-07), P02 validate pattern `lut_id` và `look.skin_protect_scope` (T-P02-01, T-P02-24), M04 mask da (tùy chọn, khi có CHG-001).
- Rủi ro: LUT thương mại thường kỳ vọng ảnh "Rec.709 display" từ camera log hoặc ảnh JPEG máy; qua DRT v1 kết quả sẽ khác ứng dụng khác — tài liệu hóa; người dùng chọn `input_space` khi nhập.
- Rủi ro pháp lý: LUT người dùng có thể vi phạm bản quyền khi chia sẻ — không tự nhúng (L01); built-in chỉ tự tạo/CC0 (Legal duyệt).
- Rủi ro đồng bộ 2 dải da tạm thời: P05 (Approved) dùng `SkinBand` v1 (Oklab 58°) ở N10/N11 cho tới sau hiệu chỉnh `IMP-COL-008`, trong khi P08 sở hữu `protect_weight` (Lab D50 48°, DEC-037/DEC-058) ở N13 — đồng bộ P05 qua CHG tiếp theo (T-P08-15).
- Mở rộng `dev://degraded`: cần CHG nhỏ bổ sung `DegradeReason::LutMissing` và trường tùy chọn `path?: string` vào `SPEC-F04` (`events.rs`, `events.md`, tăng minor `apiVersion` theo REQ-F04-20) trước khi hiện thực T-P08-10.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P08-01 — 03_COLOR §4 và IMP-COL-004 nói "resample trilinear → 33³ khi > 33, cache `.lut33`"; spec giữ nguyên tới 65³ (f32), resample tetrahedral chỉ khi > 65 để đạt NFR-037/IMP-GPU-012 với LUT 65³ phổ biến. Chấp nhận thay đổi? (VRAM 4,4 MB/LUT.) — Imaging + Tech Lead — S3 → **Chốt 2026-12-19 (CHG-0017, DEC-060):** Chấp nhận lưu LUT 3D kích thước gốc tới 65³ (`f32`, `rgba32float`), bỏ cache `.lut33`; chỉ resample tetrahedral về 65³ khi N > 65 (giới hạn parse 129). Spike đo ΔE resample 129→65 (S-P08-1) chuyển vào `verification.md`; đồng bộ `03_COLOR_SCIENCE` §4 và `IMP-COL-004` qua CHG tài liệu (T-P08-15).
- [x] Q-P08-02 — Thứ tự & Amount khi có cả `film_sim` và `lut_id`: spec áp film_sim 100 % rồi LUT, Amount trên cả chuỗi. Hay Amount chỉ cho LUT người dùng (key `lut_amount`)? — PO + UX — S3 → **Chốt 2026-12-19 (CHG-0017):** Giữ theo spec (REQ-P08-11, plan §2.8): áp `film_sim` (100 %) → `lut_id`, `look.amount` và `look.skin_protect` tính trên kết quả cả chuỗi so với đầu vào N13; `amount = 0` luôn bỏ qua toàn bộ N13 (bit-identical). Không thêm trường `film_sim_amount` vào `DevelopParams` v2 (P02); tooltip `edit.profile.lut_amount` ghi rõ điều khiển cường độ Look/LUT.
- [x] Q-P08-03 — Không gian log của hãng (S-Log3, F-Log, V-Log, LogC — whitepaper công khai) cho LUT nhập: thêm ở 1.0 hay v1? Mỗi đường cong cần xác minh license tài liệu (Legal). — PO + Legal — S4 → **Chốt 2026-12-19 (CHG-0017):** Để ngoài phạm vi 1.0 (hoãn v1.x). Bản 1.0 chỉ hỗ trợ `display_srgb`, `display_rec709_g24`, `scene_log_literaw` (nội bộ); không gian log hãng chỉ thêm ở v1.x sau khi Legal duyệt tài liệu/nhãn hiệu (Hiến chương 9.3).
- [x] Q-P08-04 — Báo "LUT thiếu" qua `dev://degraded{reason:"lut_missing"}` hay event cảnh báo riêng (F04)? — Tech Lead (F04) — S3 → **Chốt 2026-12-19 (CHG-0017):** Dùng `dev://degraded{sessionId, reason:"lut_missing", path}` (`path` = JSON Pointer `"/look/lut_id"` hoặc `"/look/film_sim"`, không truyền đường dẫn OS — Hiến chương 1.4), không tạo event/namespace mới (nhất quán DEC-028, CHG-009, SPEC-L01/L03/P09). Mở rộng cộng thêm `DegradeReason::LutMissing` + `path?: string` vào SPEC-F04 thực hiện qua CHG nhỏ trước T-P08-10 (tăng minor `apiVersion`, REQ-F04-20).
- [x] Q-P08-05 — `look.skin_protect` ánh xạ key `edit.hsl.skin_protect` (P02 ghi "cần xác nhận"); preset nghiên cứu dùng `skin_protect` 0–1 (0,6) ⇒ L01 nhân 100. Content xác nhận nghĩa tooltip "bảo vệ da khi áp look". — Content + L01 owner — S3 → **Chốt 2026-12-19 (CHG-0017):** Giữ ánh xạ `look.skin_protect` → `edit.hsl.skin_protect` (đã chốt trong P02 `params.schema.json`; `locales/{vi,en}.json` đã mô tả "khi áp preset hoặc LUT"; T-P08-15 cập nhật mô tả `skin_protect_scope` và bỏ ví dụ tên nền tảng theo DEC-096). Đơn vị trong `DevelopParams` là số nguyên 0..100 (`%`); L01 quy đổi 0..1 ×100 khi dựng preset.
- [x] Q-P08-06 — FR-045 "profile Standard/Neutral/Vivid/Portrait cho mỗi hãng": hiện thực bằng bản ghi look dựng sẵn (`b_*`, N13) hay `profile.id` (N06, P04)? P04 nói nội dung không thuộc P04. — PO + Imaging — S3 → **Chốt 2026-12-19 (CHG-0017):** FR-045 (profile camera cơ bản theo hãng, áp khi mở RAW trước tone) thuộc `profile.id` tại N06 (`SPEC-P04`, nội dung đo từ ColorChecker dựng ở `IMP-COL-006`, mẫu `camera_*`/`vn_*` trong P02, không sao chép profile hãng). `SPEC-P08` (N13, `look.film_sim` `b_*` / `look.lut_id`) chỉ đảm nhiệm lớp look sáng tạo và khung mô phỏng phim (FR-046 v1, FR-047, FR-048) sau grading.
- [x] Q-P08-07 — DEC-037 không nêu illuminant của Lab; spec dùng D50 (Bradford, như MT-0/MT-1 của P04) và chuẩn hóa Y = 0,18. Imaging xác nhận; đồng thời P05 `ops::skin` (Oklab tâm 58°) cần chuyển sang `protect_weight` này (cùng Q-P07-01). — Imaging — S3 → **Chốt 2026-12-19 (CHG-0017, DEC-058):** Xác nhận `protect_weight` dùng CIELAB D50 (Bradford từ D65, tái dùng `literaw_color::{cat, measure}`) và chuẩn hóa `Y = 0,18`. P08 sở hữu và xuất `literaw_color::skin::protect_weight` cho N13 (cả `lut` và `color_stack`); việc hợp nhất `SkinBand` v1 (Oklab 58°) của SPEC-P05 Approved sang `protect_weight` theo DEC-058 thực hiện qua CHG riêng vào P05 sau hiệu chỉnh `IMP-COL-008` (T-P08-15).
- [x] Q-P08-08 — Giới hạn 3D 129 theo TC-UNIT-PRESET-017 trong khi đặc tả Cube cho phép tới 256; FR-047 nói 17–65. Giữ 129? — QA + Imaging — S3 → **Chốt 2026-12-19 (CHG-0017, DEC-060):** Giữ giới hạn parse 3D N ≤ 129 (khớp DEC-060, `TC-UNIT-PRESET-017` và giới hạn tệp 64 MiB / NFR-032). Lưu native tới 65³, N ∈ (65, 129] resample tetrahedral về 65³.
