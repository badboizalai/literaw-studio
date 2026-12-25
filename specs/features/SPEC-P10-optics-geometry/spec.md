---
id: SPEC-P10
title: Optics & Geometry — hiệu chỉnh ống kính (mô hình lensfun tự cài đặt + DB CC-BY-SA tách rời; distortion/vignette/TCA), xoay/lật, phối cảnh, straighten, crop; GeomMap thuận/nghịch (N02, N17)
status: Approved
version: 0.3
owner: Imaging Lead (A/R) · Tech Lead (C) · Legal (C — lensfun LGPL/CC-BY-SA) · UX (C) · QA (C)
refs:
  fr: [FR-033, FR-054, FR-055, FR-056, FR-057, FR-058, FR-059, FR-060]
  us: [US-024, US-027, US-028]
  nfr: [NFR-004, NFR-034, NFR-039, NFR-032]
  br: [BR-034, BR-003]
  adr: [ADR-005]
  dec: [DEC-019, DEC-022, DEC-023, DEC-046, DEC-056, DEC-057, DEC-061, DEC-132, DEC-159]
  imp: [IMP-RAW-007, IMP-GPU-014, IMP-UI-009, IMP-SEC-003]
  depends: ["SPEC-P01 (orientation, LensInfo, focal_mm, focal_35mm, f_number)", "SPEC-P02 v0.5 (params lens.*, geometry.*; N02, N17; CHG-005)", "SPEC-P03 (CFA/N04 output)", "SPEC-P11 (tile, ROI nguồn)", "SPEC-P12 (kích thước đầu ra, Lanczos-3, DEC-046)", "SPEC-P13 (History coalesce)", "SPEC-F04 (IPC, tauri-specta, CHG-010)"]
---
# SPEC-P10 — Optics & Geometry (N02, N17)

> Thuật ngữ: Concept Clarity §2. Node theo SPEC-P02: **N02 Lens vignetting** (`lens.vignette`, `lens.enable`, `lens.profile_id`; áp trên CFA sau N01; TCA đã chuyển sang N17 — DEC-056) và **N17 Geometry** (`geometry.*` + `lens.distortion` + `lens.ca`; **một lần resample duy nhất** gộp distortion, TCA, xoay/lật, phối cảnh, straighten, crop và resize của P12 — DEC-046, DEC-159). Pháp lý: 01_OSS §16 hàng 4 + điểm pháp lý 3 + DEC-057 — **tự cài đặt** các mô hình biến dạng/vignette/TCA từ **tài liệu công khai** của lensfun (trang "Lens calibration"/mô tả định dạng DB) và **chỉ đọc DB XML CC-BY-SA 3.0 như tệp dữ liệu tách rời**, ghi công; **không** link thư viện lensfun (LGPL) ở 1.0, không đọc mã lensfun/RapidRAW (AGPL)/darktable (GPL). Ghi nhận bằng ADR mới (đề xuất) "Lens correction clean-room + DB tách rời" (Q-P10-03).

## 1. Bối cảnh & mục tiêu
Ảnh chụp ống kính góc rộng/kit (cưới, du lịch, kiến trúc) cần tự khử méo, tối góc và viền màu (US-024); mọi ảnh cần xoay/lật đúng EXIF, crop theo tỉ lệ mạng xã hội VN/CN (4:5, 9:16 cho Douyin/TikTok/Xiaohongshu) và chỉnh ngang (US-027, US-028). Mục tiêu:
1. Khớp profile tự động ≥ 80 % cặp body+lens bộ test (FR-054), tắt được, chọn tay.
2. Sai số hình học < 0,3 px (IMP-GPU-014); không viền đen; một lần resample.
3. Hàm ánh xạ hình học **thuận/nghịch** dùng chung cho eyedropper (P05), TAT (P07), mask/AI (M01/M03), tile (P11).
4. Crop không phá hủy, tỉ lệ khóa chính xác; straighten ±45°, công cụ đường kẻ ±0,1°.

## 2. Phạm vi
- Trong phạm vi:
  - Module `literaw-core::optics` (`crates/literaw-core/src/optics/`, chốt Q-P10-08): parser DB lensfun XML (`quick-xml`), tìm lens theo EXIF, nội suy hệ số, mô hình `ptlens`/`poly3`/`poly5` (distortion), `poly3`/`linear` (TCA), `pa` (vignetting).
  - N02 (vignette trên CFA) CPU + WGSL; N17 (warp tổng hợp, gồm resize đầu ra P12 theo DEC-046) CPU + WGSL, bilinear (preview) / Lanczos-3 (export).
  - `GeomMap` (`crates/literaw-core/src/geom/`): khung tọa độ S → C → O → P → V, `view_to_source`, `source_to_view`, `oriented_to_source`, `source_to_oriented`, `source_bbox(rect)`, `fit_crop`, `rotate_crop`, cùng IPC `geom_map_view_to_source`/`geom_map_source_to_view`.
  - Ước lượng TCA tự động khi không có profile (`lens.ca = true`, profile thiếu TCA).
  - Phối cảnh thủ công `geometry.perspective.{v, h, rotate, scale}` (FR-059, cờ tính năng `geom.perspective` v1).
- **Ngoài phạm vi (Out of scope):**
  - Upright tự động (FR-060, v2); defringe màu dọc trục (viền tím, phần "Defringe" của FR-055 — hoãn v1.1 theo Q-P10-04); `perspective.aspect` của FR-059 (hoãn v1.1 theo Q-P10-06).
  - DNG opcode (WarpRectilinear, FixVignetteRadial, GainMap — hoãn v1.1 theo Q-P10-05).
  - Overlay UI (lưới 1/3, tỉ lệ vàng) và tương tác crop (IMP-UI-009, U-spec) — P10 chỉ cung cấp hàm & IPC.
  - Tạo/hiệu chỉnh profile lens người dùng (calibration), cập nhật DB qua mạng.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P10-01 | Ubiquitous | Hệ thống SHALL đọc DB lensfun XML (CC-BY-SA 3.0) từ thư mục dữ liệu tách rời `resources/lensfun-db/` (kèm tệp ghi công `ATTRIBUTION.md` + bản văn license), và thư mục người dùng qua `AppPaths` (`%APPDATA%/LiteRAW/lensfun-db/`, ưu tiên khi trùng — DEC-132), bằng parser tự viết (`quick-xml`); tải lười lần đầu cần (≤ 300 ms, luồng nền); XML hỏng/thực thể ngoài ⇒ bỏ tệp đó, log, không panic (không xử lý DTD/entity). | FR-054, 01_OSS §16, IMP-RAW-007, NFR-032 |
| REQ-P10-02 | Event | WHEN `lens.enable = true` và `lens.profile_id = auto` và có EXIF, hệ thống SHALL chọn profile theo điểm khớp (plan §2.3): chuẩn hóa chuỗi (thường hóa, bỏ dấu câu, gộp khoảng trắng), khớp maker/model camera → mount + crop factor; khớp tên lens theo token (bắt buộc chứa tiêu cự/khẩu độ khi DB có), tiêu cự EXIF nằm trong dải lens, crop camera ≥ crop hiệu chuẩn × 0,96; chọn điểm cao nhất ≥ ngưỡng 0,8; hòa ⇒ không chọn (an toàn). Khi `lens.enable = false`, mọi hiệu chỉnh theo profile (vignette/distortion/TCA profile) tắt; khi `lens.profile_id = "none"`, không khớp profile (nhưng `lens.ca = true` vẫn cho phép ước lượng TCA tự động REQ-P10-06). Trên bộ test (DEC-022, cặp có trong DB và tệp có ghi tên lens) tỉ lệ khớp đúng SHALL ≥ 80 % và khớp sai ≤ 2 % trên cả bộ. Tệp chỉ có mã số lens SHALL cho "không có profile" (CHG-0061). | FR-054, US-024 |
| REQ-P10-03 | Ubiquitous | Hệ số SHALL được nội suy theo tiêu cự f (tuyến tính giữa hai mốc hiệu chuẩn bao quanh; ngoài dải ⇒ mốc gần nhất) cho distortion/TCA; vignetting nội suy theo (f, log2 N, 1/d) (song tuyến/tam tuyến; thiếu chiều ⇒ mốc gần nhất; d thiếu — như ở SPEC-P01 1.0 `ExposureInfo` ⇒ ∞, `1/d = 0`); bán kính chuẩn hóa theo quy ước công khai DB lensfun (chốt Q-P10-01, xác minh hộp đen ở S-P10-1): distortion/TCA `R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / √(1 + a_cal²)`, vignetting `R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal)`. | FR-054, FR-056, DEC-057 |
| REQ-P10-04 | Ubiquitous | Mô hình distortion (ánh xạ không méo → méo, r_u → r_d) SHALL là: `ptlens` `r_d = r_u(a r_u³ + b r_u² + c r_u + 1 − a − b − c)`; `poly3` `r_d = r_u(1 − k₁ + k₁ r_u²)`; `poly5` `r_d = r_u(1 + k₁ r_u² + k₂ r_u⁴)`; với cường độ `s = lens.distortion/100 ∈ [0, 2]`: `r_d^s = r_u + s(r_d − r_u)`. | FR-054, 02_PIPELINE N02 |
| REQ-P10-05 | Ubiquitous | Mô hình TCA SHALL là `poly3` `r_c = r_u(b_c r_u² + c_c r_u + v_c)` hoặc `linear` `r_c = k_c r_u` cho c ∈ {R, B} (G tham chiếu), áp trong N17 bằng lấy mẫu từng kênh tại `D_c(q)` (DEC-056 / CHG-005: TCA thuộc N17, cùng một lần resample với distortion); `lens.ca = false` ⇒ v_c = k_c = 1, b = c = 0. | FR-055, DEC-056 |
| REQ-P10-06 | Optional | WHERE `lens.ca = true` và profile không có TCA (hoặc không có profile), hệ thống SHALL ước lượng TCA tuyến tính k_R, k_B ∈ [0,998; 1,002] (plan §2.5: tìm kiếm bước 1e-5 tối đa tương quan gradient R–G và B–G trên pixel cạnh mạnh của L1, cache theo ảnh); trên SYN-CA và 10 ảnh có viền, độ rộng viền màu SHALL giảm ≥ 70 %. | FR-055 |
| REQ-P10-07 | Ubiquitous | N02 SHALL nhân vignette trên CFA (sau N01) theo vị trí pixel nguồn với `r = |p − c_S| / R_n_vig`: `V(r) = 1 + k₁r² + k₂r⁴ + k₃r⁶` (`pa`), `g = clamp(max(V, 0,125)^(−v), 1/8, 8)`, `v = lens.vignette/100 ∈ [0, 2]` (`lens.enable = false` hoặc `v = 0` ⇒ bỏ qua N02, bit-identical); trên ảnh phẳng tổng hợp với V đã biết, độ đồng đều sau hiệu chỉnh SHALL ≤ 1 % (v = 1). | FR-056 |
| REQ-P10-08 | Ubiquitous | Hướng ảnh SHALL là phần tử nhóm D4 `Ω = F^{flip_h} ∘ R_{rotate} ∘ E` (E = EXIF orientation 1–8 của P01; `rotate` theo chiều kim đồng hồ; lật dọc = `rotate 180` + `flip_h`); 8 orientation EXIF × 4 rotate × 2 flip SHALL cho ánh xạ pixel đúng (100 % bộ test). | FR-033, US-027 |
| REQ-P10-09 | Event | WHEN `rotate`/`flip_h` đổi, IPC `geom_rotate({sessionId, delta, flipH, flipV})` SHALL biến đổi `geometry.crop` (và `angle`, `perspective.h/rotate` đổi dấu khi lật) tương ứng trong **cùng một patch nguyên tử** (1 entry History, trả `{paramsVersion}`) để vùng ảnh đã crop giữ nguyên nội dung. | FR-033, FR-057, SPEC-P13 |
| REQ-P10-10 | Ubiquitous | Phối cảnh (sau cờ tính năng `geom.perspective`) SHALL là phép đồng nhất `H = T_c·S_σ·K·R_z(ψ)·R_y(β)·R_x(α)·K⁻¹·T_c⁻¹` với `α = 30°·v/100`, `β = 30°·h/100`, `ψ = perspective.rotate`, `σ = scale/100`, `K` tiêu cự `f_px = f35/43,27·diag_px` (thiếu `focal_35mm` ⇒ 28 mm, chốt Q-P10-06), tâm ảnh làm gốc; mặt phẳng điểm ảnh ánh xạ không vượt chân trời (`w > 1e-3`), vi phạm ⇒ điểm không hợp lệ. | FR-059, US-028 |
| REQ-P10-11 | Ubiquitous | Crop/straighten SHALL định nghĩa trên khung P (sau lens, hướng và phối cảnh; kích thước W_O × H_O): tâm `c = ((x + w/2)W_O, (y + h/2)H_O)`, điểm đầu ra `(u, v)` ∈ [0, W_out) × [0, H_out) ánh xạ `q = c + R(θ)·(((u + ½)/W_out − ½)·w·W_O, ((v + ½)/H_out − ½)·h·H_O)` với `R(θ) = [[cos θ, −sin θ], [sin θ, cos θ]]` (trục y xuống), θ = `crop.angle` (θ > 0: nội dung quay ngược chiều kim đồng hồ trên màn hình); ràng buộc `x + w ≤ 1`, `y + h ≤ 1`. | FR-057, FR-058, P02 schema |
| REQ-P10-12 | Event | WHEN `crop.aspect` ≠ `free`/`custom`, kích thước đầu ra (trước resize P12) SHALL là `(a·k, b·k)` với a:b tỉ lệ (original = tỉ lệ khung O rút gọn theo ƯCLN, nếu a·b > 10⁴ dùng `round(w·W_O) × round(w·W_O·b/a)`), `k = ⌊min(w·W_O/a, h·H_O/b)⌋` — tỉ lệ chính xác tuyệt đối; `free` ⇒ `(round(w·W_O), round(h·H_O))`. | FR-057 |
| REQ-P10-13 | Ubiquitous | `fit_crop(params)` SHALL trả hình chữ nhật lớn nhất cùng tâm (ưu tiên) cùng tỉ lệ, góc θ, nằm hoàn toàn trong vùng hợp lệ (ảnh của khung nguồn qua bản đồ ngược, kiểm 256 điểm biên/cạnh + tìm nhị phân tỉ lệ, sai ≤ 0,5 px); UI SHALL gọi khi người dùng đổi θ/phối cảnh/distortion với "Giới hạn trong ảnh" bật (mặc định bật) và áp thay đổi tham số nguồn cùng `geometry.crop` mới trong **cùng một patch nguyên tử** kèm `coalesce_key` của thao tác kéo để gộp vào 1 bước undo (`REQ-P13-17/-18`, chốt Q-P10-07); distortion có tự co giãn `s_auto` để khung C không có vùng rỗng. | IMP-GPU-014, FR-058, SPEC-P13 |
| REQ-P10-14 | Unwanted | IF điểm lấy mẫu rơi ngoài ảnh nguồn (fit_crop tắt hoặc sai số) THEN N17 SHALL kẹp biên (clamp-to-edge), không tô đen, và trả cờ trạng thái `outOfBounds = true` trong kết quả render (bổ sung trường tùy chọn tương thích ngược `outOfBounds?: boolean` cho event `dev://render-state` qua CHG nhỏ F04/P02); NaN/Inf trong hệ số profile ⇒ profile bị loại khi nạp. | IMP-GPU-014, Hiến chương 12.1 |
| REQ-P10-15 | Ubiquitous | `GeomMap` SHALL cung cấp ánh xạ giữa khung S (lưới pixel nguồn N04) – C (khử méo) – O (hướng) – P (phối cảnh) – V (đầu ra/view): thuận V→S là đánh giá trực tiếp; nghịch S→V dùng Newton cho distortion (≤ 8 vòng, dừng < 1e-4 px) và nghịch đảo đồng nhất; round-trip SHALL < 0,01 px trên toàn khung hợp lệ; IPC `geom_map_view_to_source({sessionId, points})` và `geom_map_source_to_view({sessionId, points})` (≤ 1 ms/1 000 điểm). | P05 eyedropper, P07 TAT, M03 Q8 |
| REQ-P10-16 | Ubiquitous | `source_bbox(out_rect, halo_out)` SHALL trả hình chữ nhật S bao toàn bộ điểm nguồn cần cho `out_rect` (lấy mẫu biên dày 1 px + đỉnh + hỗ trợ kernel × hệ số co giãn cục bộ) để P11 lập tile; bao luôn chứa mọi pixel thực sự đọc (kiểm bằng ghi vết). | P11 REQ-P11-14 |
| REQ-P10-17 | Ubiquitous | N17 SHALL lấy mẫu một lần (gộp resize đầu ra P12 theo DEC-046, Q-P10-09): preview bilinear; export Lanczos-3 trong linear với bán kính hỗ trợ `3·max(1, 1/λ)` (λ = hệ số co giãn cục bộ nhỏ nhất của Jacobian), trọng số chuẩn hóa; sai số hình học trên lưới SYN-GRID (méo + phối cảnh + xoay biết trước) SHALL < 0,3 px; preview vs export SSIM ≥ 0,98. | IMP-GPU-014, BR-034, NFR-039, DEC-046 |
| REQ-P10-18 | Event | WHEN người dùng kéo đường kẻ straighten từ p₁ tới p₂ trên view, hệ thống SHALL đổi về khung P, tính `φ = atan2(Δy, Δx)`, chọn trục gần nhất (ngang nếu |φ mod 180°| gần 0/180, dọc nếu gần 90°) và đặt θ sao cho đường đó thẳng trục; θ ∈ [−45°, 45°], sai số ≤ 0,1° trên đường tổng hợp. | FR-058 |
| REQ-P10-19 | State | WHILE kéo slider `lens.*`/`geometry.*`, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C); N17 @L2 ≤ 0,4/1/3 ms; N17 export 24MP Lanczos-3 (có TCA) ≤ 25/60/180 ms; N02 @L0 ≤ 1/3/8 ms; tìm profile ≤ 5 ms sau khi DB đã nạp. | DEC-023, NFR-004 |
| REQ-P10-20 | Ubiquitous | CPU tham chiếu SHALL tồn tại cho N02, N17 và `GeomMap`; GPU vs CPU MT-1 (ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 × adapter); tile vs full-frame ΔE00 max ≤ 0,1; kết quả tất định (NFR-034). | NFR-034, TC-INT-PIPE-009 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P10-01** (REQ-P10-01) — Given DB lensfun chính thức + 30 tệp XML hỏng/độc (entity, sâu 10⁴, thuộc tính khổng lồ), When nạp, Then số lens nạp = số trong DB hợp lệ, tệp hỏng bị bỏ có log, fuzz `lensdb_parse` 1 h không crash; thời gian nạp ≤ 300 ms.
  - Kiểm chứng: TC-UNIT-OPT-001
- **AC-P10-02** (REQ-P10-02) — Given bộ LENS-SET (≥ 100 RAW thuộc 7 nhóm DEC-022 có nhãn lens thật), When auto, Then khớp đúng ≥ 80 % trên cặp có trong DB mà tệp có ghi tên lens, khớp sai ≤ 2 % trên cả bộ; tệp chỉ có mã số và cặp không có trong DB ⇒ "không có profile" (không đoán). Báo cáo SHALL ghi riêng số tệp chỉ có mã số và tỉ lệ trên toàn bộ cặp có trong DB (CHG-0061).
  - Kiểm chứng: TC-INT-OPT-001
- **AC-P10-03** (REQ-P10-03, 04, 05) — Given hệ số tổng hợp và DB có 2 mốc tiêu cự, When đánh giá ở mốc và giữa mốc, Then bằng công thức tham chiếu Python độc lập (≤ 1e-6); s = 0 ⇒ ánh xạ đồng nhất; s = 2 ⇒ ngoại suy đúng; ca = false ⇒ kênh trùng nhau.
  - Kiểm chứng: TC-UNIT-OPT-002
- **AC-P10-04** (REQ-P10-06) — Given SYN-CA (cạnh đen–trắng với TCA tuyến tính biết trước ±0,0008) và 10 ảnh G4 có viền, When ước lượng, Then |k − k_true| ≤ 1e-4; độ rộng viền giảm ≥ 70 %.
  - Kiểm chứng: TC-GOLD-OPT-001
- **AC-P10-05** (REQ-P10-07) — Given ảnh phẳng tổng hợp nhân V(r) biết trước, When v = 0/1/2, Then 0 ⇒ bit-identical; 1 ⇒ độ lệch ≤ 1 %; 2 ⇒ g = V^(−2) (± 1e-6); g ∈ [1/8, 8].
  - Kiểm chứng: TC-UNIT-OPT-003
- **AC-P10-06** (REQ-P10-08, 09) — Given ảnh mũi tên bất đối xứng với 8 EXIF orientation × 4 rotate × 2 flip, When render, Then đúng hướng 64/64; Given crop lệch tâm, When xoay 90° rồi lật, Then nội dung trong crop không đổi (so khớp ≤ 1 px), một patch duy nhất.
  - Kiểm chứng: TC-UNIT-GEO-001
- **AC-P10-07** (REQ-P10-10, 11, 12, 17) — Given SYN-GRID (lưới điểm + méo/phối cảnh/xoay/crop biết trước), When N17 CPU và GPU, Then sai số vị trí điểm < 0,3 px; mọi tỉ lệ enum cho W_out/H_out đúng tuyệt đối a/b; preview vs export SSIM ≥ 0,98.
  - Kiểm chứng: TC-UNIT-GEO-002, TC-GOLD-GEO-001
- **AC-P10-08** (REQ-P10-13, 14) — Given θ ∈ {±5°, ±30°, ±45°} + phối cảnh v = ±60 + distortion pincushion, When `fit_crop`, Then crop trả về không chứa điểm ngoài vùng hợp lệ (0 pixel kẹp biên) và diện tích ≥ 99 % tối ưu (so tìm kiếm dày); khi "Giới hạn trong ảnh" bật, thay đổi tham số nguồn + `geometry.crop` tạo đúng 1 bước undo (coalesce theo P13); tắt giới hạn ⇒ không có pixel đen, cờ `outOfBounds = true`.
  - Kiểm chứng: TC-UNIT-GEO-003
- **AC-P10-09** (REQ-P10-15, 16) — Given 10⁴ điểm ngẫu nhiên trong vùng hợp lệ cho 50 cấu hình, When V→S→V và S→V→S, Then round-trip < 0,01 px; `source_bbox` chứa mọi pixel đọc (ghi vết) và không lớn hơn 1,2 × bao tối thiểu; IPC 1 000 điểm ≤ 1 ms.
  - Kiểm chứng: TC-UNIT-GEO-004
- **AC-P10-10** (REQ-P10-18) — Given đường tổng hợp nghiêng 0,05°…44,9° (ngang và dọc), When công cụ đường kẻ, Then |θ − θ_true| ≤ 0,1°.
  - Kiểm chứng: TC-UNIT-GEO-005
- **AC-P10-11** (REQ-P10-20) — Given 20 ảnh G2/G4 + SYN-GRID, When GPU (dgpu/igpu/software) vs CPU, tile vs full (61MP), Then MT-1 đạt; tile ΔE00 max ≤ 0,1; 2 lần chạy bit-identical.
  - Kiểm chứng: TC-INT-PIPE-009, TC-INT-GEO-001
- **AC-P10-12** (REQ-P10-19) — Given Tier A/B/C, When đo N02/N17/tìm profile và kéo slider 60 Hz 5 s, Then ≤ ngân sách §5; hồi quy > 10 % chặn merge.
  - Kiểm chứng: TC-PERF-GEO-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu (A / B / C) | Cách đo | TC |
|---|---|---|---|
| Nạp DB lensfun (lười, nền) | ≤ 300 ms | criterion | TC-PERF-GEO-001 |
| Tìm profile | ≤ 5 ms | criterion | TC-PERF-GEO-001 |
| N02 vignette @L0 24MP | ≤ 1 / 3 / 8 ms | criterion | TC-PERF-GEO-001 |
| N17 @L2 (bilinear, TCA) | ≤ 0,4 / 1 / 3 ms | criterion | TC-PERF-GEO-001 |
| N17 export 24MP Lanczos-3 + TCA | ≤ 25 / 60 / 180 ms | criterion | TC-PERF-GEO-001 |
| `geom_map_*` 1 000 điểm | ≤ 1 ms | criterion | TC-UNIT-GEO-004 |
| Kéo slider → frame | p95 ≤ 16 / 33 / 60 ms | e2e | TC-PERF-GEO-001 |
| Hình học | < 0,3 px; round-trip < 0,01 px | SYN-GRID | TC-UNIT-GEO-002, TC-UNIT-GEO-004 |

## 6. UX, i18n, tooltip, hướng dẫn
- Key có sẵn: `edit.optics.{lens_profile, chromatic, distortion, vignette_fix}`, `edit.crop.{aspect, straighten, auto_upright, rotate_flip}`.
- Key mới (đề xuất; perspective đã trong danh sách chờ P02 §3): `edit.crop.perspective_v`, `…_h`, `…_rotate`, `…_scale`, `edit.crop.constrain` ("Giới hạn trong ảnh"), `edit.crop.straighten_tool`, `edit.optics.profile_none` ("Không có profile cho ống kính này"), `edit.optics.profile_manual`, `edit.optics.db_attribution` (ghi công lensfun CC-BY-SA trong About), `edit.optics.ca_auto`.
- Tooltip đề xuất (vi): `edit.optics.lens_profile` "Tự sửa méo, tối góc theo ống kính trong EXIF. Tắt nếu muốn giữ hiệu ứng gốc."
- Hiển thị tên lens khớp + mức tin cậy; danh sách chọn tay lọc theo mount; "Không có profile" không phải lỗi (toast thông tin).
- Guide: `07-ong-kinh-va-cat#profile`, `#cat-va-xoay` (đề xuất). About/Credits: ghi công DB lensfun (CC-BY-SA 3.0) — Legal duyệt.

## 7. Dữ liệu & hợp đồng
- `contracts/geom_types.rs` — `LensProfile`, `DistortionModel`, `TcaModel`, `VignetteModel`, `LensDb`, `LensMatch`, `LensMatchReason`, `Orientation` (D4), `GeomMap`, `CropRect`, `fit_crop`, `rotate_crop`, struct GPU (`VignetteParamsGpu` 48 B, `WarpParamsGpu` 192 B) và kiểu IPC (`specta::Type`, không dùng `u64`/`i64` theo DEC-162).
- `contracts/geom_uniforms.wgsl` — `VignetteParams` (48 B), `WarpParams` (192 B), hàm `vignette_gain`, `distort_radius`, `tca_scale`, `warp_v_to_c`, `warp_c_to_s`, `lanczos3`.
- `contracts/geom_ipc.schema.json` — IPC `geom_map_view_to_source`, `geom_map_source_to_view`, `geom_rotate`, `geom_fit_crop`, `lens_list_profiles`, `LensMatch`, `CropRect`; đặt `pub` command trong `crates/literaw-app/src/ipc/commands.rs` (qua `ipc::geom`, SPEC-F04 / DEC-162).
- **Không thêm trường `DevelopParams`** (giữ nguyên `SPEC-P02` params/2). `lens.profile_id = "lf:<maker>/<model>"` (khớp pattern P02). Hướng EXIF lấy từ P01, không lưu trong params.

## 8. Rủi ro & phụ thuộc
- Quy ước chuẩn hóa bán kính và hiệu chỉnh crop factor của DB lensfun phải đúng tuyệt đối, nếu không khử méo sai — đã chốt công thức tại Q-P10-01 và bắt buộc kiểm chứng hộp đen bằng ảnh lưới chụp thật trên 5 ống kính (không đọc mã LGPL) ở spike `S-P10-1` (`T-P10-18`, `verification.md` `V-P10-Q01`) trước khi chốt `T-P10-07`.
- TCA ở N17 (DEC-056) làm demosaic chạy trên ảnh còn TCA — mất chất lượng nhỏ ở viền; đổi lại một lần resample, không resample CFA.
- Mask/AI (M01/M03) trong khung O phải đi qua `GeomMap` (`oriented_to_source`/`source_to_oriented`) — đổi profile/distortion làm mask dịch tương ứng (đúng ý), khớp DEC-061.
- Cờ `outOfBounds?: boolean` trên `dev://render-state` (REQ-P10-14) cần CHG nhỏ tương thích ngược cho `SPEC-F04`/`SPEC-P02` (theo dõi ở `T-P10-17` và `verification.md`).
- Phụ thuộc: P01 `ImageMeta`/`LensInfo`/orientation (`distance_m` vắng ⇒ ∞); P11 tile planner dùng `source_bbox`; P12 kích thước đầu ra (resize trong N17 theo DEC-046); P05/P07 hiện dùng stub identity cho `view_to_source`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P10-01 — Quy ước chuẩn hóa bán kính của DB lensfun (distortion/TCA: đơn vị = nửa cạnh ngắn của khung hiệu chuẩn; vignetting: nửa đường chéo) và công thức chuyển crop factor/aspect-ratio phải xác nhận từ tài liệu công khai + ảnh lưới thật (không đọc mã LGPL). — Imaging + Legal — S2 → **Chốt 2026-12-19 (CHG-0019):** Chốt công thức theo tài liệu công khai lensfun: distortion/TCA `R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / √(1 + a_cal²)` (nửa cạnh ngắn khung hiệu chuẩn, `a_cal` mặc định `1.5`), vignetting `R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal)` (nửa đường chéo khung hiệu chuẩn; sửa ngược tỉ số `cf_cal/cf_cam` trong plan §2.2). Xác minh hộp đen bằng ảnh lưới chụp thật trên 5 ống kính (FF/APS-C/MFT, clean-room — DEC-057) tại spike `S-P10-1` (`T-P10-18`) trước khi chốt `T-P10-07`, ghi kết quả vào `verification.md` (`V-P10-Q01`).
- [x] Q-P10-02 — Đã đóng bởi CHG-005 / DEC-056 (TCA trong `GeomMap` N17; `/lens/ca` → N17; N02 chỉ còn vignetting).
- [x] Q-P10-03 — Không dùng thư viện lensfun (LGPL, link động) ở 1.0; đề xuất ADR mới (đề xuất) chốt clean-room + DB tách rời, ghi công trong About, cho phép người dùng thay DB. — Legal + Tech Lead — S2 → **Chốt 2026-12-19 (CHG-0019):** Chốt theo **DEC-057**: 1.0 không link thư viện lensfun (LGPL); tự cài đặt clean-room từ tài liệu công khai; phân phối DB XML CC-BY-SA 3.0 trong thư mục dữ liệu tách rời `resources/lensfun-db/` kèm `ATTRIBUTION.md` + bản văn license và ghi công trong About; cho phép người dùng ghi đè qua `AppPaths` (`%APPDATA%/LiteRAW/lensfun-db/`). ADR mới (đề xuất) + duyệt ghi công Legal theo dõi tại `T-P10-17` và `verification.md` (`V-P10-Q03`).
- [x] Q-P10-04 — "Defringe" (viền tím dọc trục) trong FR-055 chưa có tham số trong P02 (`lens.ca` chỉ là bool). Thêm `lens.defringe{amount, hue range}` (P02 CHG) hay hoãn v1? — PO + Imaging — S3 → **Chốt 2026-12-19 (CHG-0019):** Hoãn defringe màu dọc trục sang **v1.1** (giữ trong Out of scope 1.0, không sửa `SPEC-P02` `params/2` đã Approved). Trong 1.0, `FR-055` đáp ứng bằng khử TCA theo profile + auto-TCA (`REQ-P10-05/-06`, giảm viền ≥ 70 %).
- [x] Q-P10-05 — DNG opcode list (WarpRectilinear/FixVignetteRadial) từ điện thoại/Leica: áp thay profile lensfun? (P01 hiện không xuất opcode.) — Imaging — S3 → **Chốt 2026-12-19 (CHG-0019):** Hoãn DNG opcode list (`WarpRectilinear`, `FixVignetteRadial`, `GainMap`) sang **v1.1** (giữ trong Out of scope 1.0, không mở rộng `SPEC-P01` đã Approved). Trong 1.0, ảnh DNG dùng profile lensfun (EXIF/thủ công) và auto-TCA.
- [x] Q-P10-06 — Phối cảnh: góc tối đa 30° cho v/h = ±100 và f35 mặc định 28 mm khi thiếu EXIF là tạm; UX duyệt cảm giác slider. FR-059 có "Aspect" nhưng schema P02 không có `perspective.aspect` — thêm (CHG P02) hay bỏ? — UX + Imaging — S3 → **Chốt 2026-12-19 (CHG-0019):** (1) Chốt `PERSPECTIVE_MAX_DEG = 30.0°` cho `v/h = ±100` và `DEFAULT_F35_MM = 28.0 mm` khi thiếu EXIF `focal_35mm` (UX rà soát cảm giác slider trước khi bật cờ `geom.perspective` — `verification.md` `V-P10-Q06`); (2) không thêm `perspective.aspect` ở 1.0 (giữ nguyên `SPEC-P02` `params/2` đã Approved: `v, h, rotate, scale`), hoãn `perspective.aspect` sang v1.1.
- [x] Q-P10-07 — `fit_crop` khi bật "Giới hạn trong ảnh" sửa `geometry.crop` (patch có lịch sử) — có gộp vào cùng bước undo với thao tác xoay không (P13)? — UX + P13 owner — S3 → **Chốt 2026-12-19 (CHG-0019):** Có — gộp vào **cùng một bước undo**. Khi "Giới hạn trong ảnh" bật, thay đổi tham số nguồn (`crop.angle`, `perspective.*`, `lens.distortion`) và `geometry.crop` do `fit_crop` tính ra được áp trong **cùng một patch nguyên tử** kèm `coalesce_key` của thao tác kéo (`REQ-P13-17/-18`, không cần sửa SPEC-P13).
- [x] Q-P10-08 — Crate mới `literaw-optics` hay module trong `literaw-color`/`literaw-core` (bản đồ CLAUDE.md chỉ có 8 crate)? — Tech Lead — S4 → **Chốt 2026-12-19 (CHG-0019):** Đặt thành **module `literaw-core::optics`** (`crates/literaw-core/src/optics/`), không tạo crate mới `literaw-optics` — tuân thủ `01_REPO_STRUCTURE.md` §1–2 và `Cargo.toml`, tránh phụ thuộc vòng với `geom::GeomMap`, `raw::ImageMeta`, `ops::pyramid` và `nodes::{lens_vignette, geometry}`; thêm `quick-xml` (MIT, BOM §11) vào `literaw-core` sau `cargo deny check`.
- [x] Q-P10-09 — Vị trí resize đầu ra: spec theo Q-P11-09/Q-P12-04 (gộp vào N17). Nếu Image Scientist chọn N19, `WarpParams.out_scale` = 1 và P12 tự resize. — Image Scientist — S3 → **Chốt 2026-12-19 (CHG-0019):** Chốt theo **DEC-046** — resize khi export **gộp vào lần resample tuyến tính duy nhất của N17** (`GeomMap.out_scale`, `WarpParams.out_size` là kích thước đích cuối cùng; downscale > 4× đọc từ pyramid level tương ứng để bán kính Lanczos-3 ≤ 12 px); N19 chỉ còn output sharpening (P12).
