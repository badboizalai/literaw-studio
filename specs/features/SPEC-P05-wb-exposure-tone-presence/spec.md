---
id: SPEC-P05
title: White balance + Exposure + Highlight reconstruction + Tone vùng (Highlights/Shadows/Whites/Blacks/Contrast, local tone) + Presence (Texture/Clarity/Dehaze/Vibrance/Saturation) + DRT v1 (output tone transform)
status: Approved
version: 0.2
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C) · UX/Content (C) · Legal (C — bằng sáng chế thuật toán, dataset)
refs:
  fr: [FR-021, FR-022, FR-023, FR-024, FR-025, FR-026, FR-119]
  us: [US-014, US-015, US-016, US-017, US-018]
  nfr: [NFR-004, NFR-016, NFR-018, NFR-025]
  adr: [ADR-005]
  dec: [DEC-019, DEC-023]
  imp: [IMP-GPU-008, IMP-GPU-009, IMP-GPU-010, IMP-PIPE-008, IMP-COL-008]
  depends: [SPEC-P01, SPEC-P02, SPEC-P03 (giai đoạn H trong N04, mặt nạ clip), SPEC-P04 (CCT/xy, cam_to_work, Oklab, ΔE00, MT-1, N18), SPEC-F02 (GpuContext), SPEC-F04 (IPC)]
---
# SPEC-P05 — WB, Exposure, Tone, Presence, DRT v1

> Thuật ngữ: Concept Clarity §2 (**Scene-referred**, **Working space = linear Rec.2020** — DEC-019, **Preview vs Export**, **Local tone**), §3 (CPU vs GPU ΔE00 p95 ≤ 0.5; preview vs export p95 ≤ 1.0; ColorChecker mean ≤ 3 / max ≤ 6 do P04 gate). Hiến chương 4.1–4.4 (float linear, không clip ngầm, CPU ref, test trước), 8.1/9 (clean-room: darktable filmic/sigmoid/AgX, RawTherapee, RapidRAW chỉ **LEARN** — không đọc mã GPL, chỉ tài liệu/bài báo/hành vi). Node (P02 `path-to-node.md`): **N05** WB (fused vào kernel `color_base` của P04), **N07** Exposure (fused cùng N05+N06), **giai đoạn H** highlight reconstruction (cuối N04 — Q-P05-01), **N08** Tone vùng, **N10** Texture/Clarity/Dehaze, toán Vibrance/Saturation (thực thi trong **N11** của P07 — Q-P05-02), **DRT v1** (thực thi trong N18 của P04, encode/decode của N09/P06, nghịch đảo ở N06-RGB).

## 1. Bối cảnh & mục tiêu
Nhóm "Basic" là nơi người dùng phổ thông chỉnh 80% thời gian (tooltip catalog: Nhiệt độ, Sắc độ, Phơi sáng, Tương phản, Vùng sáng/tối, Điểm trắng/đen, Kết cấu, Độ rõ, Khử mù, Độ rực, Bão hòa). Mục tiêu:
1. **WB** đúng vật lý (temp/tint ↔ multipliers qua mô hình camera P04), as-shot/auto/eyedropper; **Exposure** = nhân tuyến tính 2^EV đúng tuyệt đối (FR-022).
2. **Highlight reconstruction** ("opposed" tự thiết kế) để vùng cháy không ám hồng và giữ được chút màu.
3. **Tone vùng** cục bộ không halo (FR-023), cùng một kết quả ở preview, 1:1 và export (tile = full).
4. **Presence** (Texture/Clarity/Dehaze, Vibrance/Saturation) có **bảo vệ da** — trọng tâm "đẹp chuẩn Á": vibrance/texture không làm da cam/sần.
5. **DRT v1** — phép biến đổi tone scene→display cố định, khả nghịch, giữ xám 18%, highlight mềm, làm "xương sống" cho P04 N18, P06 curve, ảnh RGB nguồn. Lựa chọn dựa trên **tìm hiểu** (LEARN-only) filmic/sigmoid/AgX của darktable và tài liệu công khai.

## 2. Phạm vi
- Trong phạm vi:
  - `literaw-core::nodes::{wb, exposure, tone, presence}` + `literaw-core::ops::{vibsat, skin}` (CPU reference f32) và WGSL tương ứng; `literaw-color::drt` (DRT v1, CPU + WGSL function library).
  - WB: `wb.mode = as_shot | auto | custom | picker`, `temp_k` 2000–50000 K, `tint` −150..150 → multipliers; auto WB thống kê; eyedropper; preset WB (UI); IPC `dev_wb_info`, `dev_wb_pick`.
  - Exposure `exposure.ev` −5..+5 EV + base EV theo camera/profile; `exposure.hl_reconstruct = off | clip | opposed` (thuật toán, chạy ở giai đoạn H của N04 — hiện thực trait `HighlightStage` do P03 gọi).
  - Tone `tone.{highlights, shadows, whites, blacks, contrast}` −100..100, `tone.method = auto | guided | llf`.
  - Presence `presence.{texture, clarity, dehaze}` −100..100, `presence.skin_protect`; `vibrance`, `saturation` −100..100 (toán + WGSL fn; node N11 do P07 lắp).
  - Auto tone v0 (FR-026, thống kê, không AI) — IPC `dev_auto_tone` trả **patch đề xuất**; trọng số da (hue-band) dùng chung.
  - DRT v1 forward/inverse + bảng so sánh LEARN filmic/sigmoid/AgX.
- **Ngoài phạm vi (Out of scope):**
  - Ma trận camera, DCP, working space, gamut map, mã hóa đầu ra, ICC (P04); demosaic + mặt nạ clip (P03); tone curve điểm/parametric (P06); HSL/grading và **vị trí/thứ tự node N11** (P07); LUT/film sim (P08); denoise/sharpen (P09); mask cục bộ áp các tham số này (M-spec).
  - Auto tone bằng AI (v1, FR-026 "v1 dùng model AI"), auto WB học máy, WB theo vùng/mixed lighting; AI skin mask (dùng khi có — Q-P05-09).
  - UI slider (U-spec): chỉ đặc tả ánh xạ đề xuất slider ↔ giá trị + key i18n.
  - Người dùng chọn DRT/tone mapper khác (filmic/sigmoid/AgX tùy chọn) — không có ở 1.0; DRT không có tham số người dùng.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P05-01 | Ubiquitous | N05 SHALL nhân ảnh camera-native (đầu ra N04) với multipliers `m = (m_R, 1, m_B)` (chuẩn hóa G = 1); multipliers được tính trên CPU mỗi lần params đổi và truyền vào `ColorBaseParams.wb_mul` (kernel fused P04). | 02 N05, P04 REQ-P04-06 |
| REQ-P05-02 | Ubiquitous | Với `mode ∈ {custom, picker}`, hệ thống SHALL tính `xy = xy_from_cct_duv(temp_k, Duv)` với `Duv = −tint/3000` (tint dương = magenta), `CN = normalize_G(CM(T)·XYZ(xy))` qua mô hình camera P04 (nội suy mired tại T), `m = 1/CN`; hàm SHALL đơn điệu (temp tăng → m_B/m_R giảm → ảnh ấm hơn). | TC-UNIT-COLOR-001, -002, plan §2 |
| REQ-P05-03 | Ubiquitous | Ánh xạ ngược multipliers → (temp, tint) SHALL hội tụ với sai số round-trip ≤ 20 K (2000–20000 K) và ≤ 1 đơn vị tint; temp 5500 K tint 0 trên camera ảo D55 cho `m` = identity ± 1e-4. | TC-UNIT-COLOR-003, -001 |
| REQ-P05-04 | State | WHILE `mode = as_shot`, N05 SHALL dùng trực tiếp `wb_as_shot` của P01 (không qua temp/tint); `temp_k/tint` trong params bị bỏ qua; `dev_wb_info` SHALL trả (temp, tint) tương đương để UI hiển thị. | P02 schema `wb.mode` |
| REQ-P05-05 | Event | WHEN `mode = auto`, hệ thống SHALL ước lượng neutral bằng shades-of-gray p = 6 trên ảnh L3 cân bằng as-shot, loại pixel clip (mặt nạ A), quá tối (Y < 2⁻⁸·p99), chroma cao (top 5%) và trong hue-band da; kết quả xác định (deterministic), cache theo ảnh, giới hạn trong phạm vi slider. | IMP-PIPE-008 |
| REQ-P05-06 | Event | WHEN người dùng chấm eyedropper tại (x, y) bán kính r, `dev_wb_pick` SHALL lấy trung bình camera-native (bỏ pixel clip) trong ô (2r+1)², suy ra (temp, tint) và trả về patch `{wb:{mode:"picker", temp_k, tint}}`; sau khi áp, vùng xám đó SHALL có ΔE00 so với xám trung tính cùng L\* < 2. | FR-021 |
| REQ-P05-07 | Unwanted | IF (temp, tint) suy ra nằm ngoài [2000, 50000] × [−150, 150] hoặc vùng chấm toàn pixel clip/quá tối THEN `dev_wb_pick` SHALL kẹp vào biên và trả kèm cờ `clamped` (UI hiện toast `edit.wb.picker_out_of_range`) hoặc trả `E_INVALID_ARG{path:"wb_pick", reason:"clipped_or_dark"}`; không đổi params. | Hiến chương 4.3 |
| REQ-P05-08 | Ubiquitous | N07 SHALL nhân ảnh working với `gain = 2^(ev + base_ev)` (không kẹp, không tone); `base_ev = BaselineExposure (DNG) + BaselineExposureOffset (DCP) + lrprofile.base_ev_offset + camera_table (mặc định 0)`; exposure +1 EV SHALL nhân đôi giá trị linear với sai số tương đối < 0,5% (f32 tính, RGBA16F lưu). | FR-022, TC-UNIT-COLOR-013 |
| REQ-P05-09 | Ubiquitous | Highlight reconstruction SHALL chạy ở **giai đoạn H cuối N04** (không gian camera, cân bằng as-shot, dùng bit clip kênh A của P03) qua trait `HighlightStage`; `off` = không đổi; `clip` = kẹp mọi kênh về mức clip nhỏ nhất (trắng trung tính); `opposed` = tái tạo theo tỉ lệ sắc độ lan truyền từ vùng chưa clip (plan §3): kênh chưa clip giữ nguyên bit, kênh clip chỉ tăng (x'_c ≥ x_c), tăng tối đa +3 EV. Nguồn RGB dùng `clip` (P02 `default_rgb`); với nguồn RGB giai đoạn H không tồn tại (N04 bị thay) nên `exposure.hl_reconstruct` bị ẩn khỏi catalog (REQ-P02-22). Vị trí/key/dirty do P02 REQ-P02-33…37 định nghĩa: path `/exposure/hl_reconstruct` → N04, N07 chỉ đọc `exposure.*` trừ `hl_reconstruct` (halo N07 = 0), key N04 thêm `hl_mode` + `HighlightStage.impl_version` (bỏ khi `off`). | P03 REQ-P03-02, Q-P05-01, DEC-036, CHG-003 |
| REQ-P05-10 | Ubiquitous | N08 SHALL làm việc trên log-luminance `ℓ = log2(Y/0.1845)` (Y Rec.2020) và áp hệ số `2^(ℓ'−ℓ)` lên RGB (giữ tỉ lệ kênh → không đổi chromaticity); `highlights/shadows` tác động qua **lớp nền cục bộ** B (guided filter hoặc local Laplacian), `whites/blacks/contrast` theo điểm trên ℓ; ánh xạ slider→EV theo plan §4 (H ±1,5 EV, S ±2,0 EV, W ±1,0 EV, B ±1,5 EV, contrast độ dốc 0,5–1,5 quanh xám). | FR-023, FR-022, IMP-GPU-009 |
| REQ-P05-11 | Ubiquitous | Với mọi tổ hợp tham số, ánh xạ tone điểm-ảnh (trên vùng phẳng, B = ℓ) SHALL **đơn điệu tăng nghiêm ngặt** (độ dốc ≥ 0,1); với từng slider riêng lẻ độ dốc SHALL ≥ 0,4; mọi slider = 0 SHALL là identity (bit-identical, node được bỏ qua); highlights −100 không làm sáng pixel nào; whites/blacks đơn điệu theo giá trị slider. | TC-UNIT-CURVE-014, TC-UNIT-COLOR-014 |
| REQ-P05-12 | Ubiquitous | `tone.method = auto` SHALL chọn **guided** ở mọi Quality (preview = export, không "nhảy" khi settle); `llf` SHALL dùng Fast Local Laplacian (K = 8 mức tham chiếu, σ_r = 1 EV) ở mọi Quality; hai phương pháp dùng cùng hàm Δ(·) nên khác nhau chỉ ở cách tách nền. | Q-P05-10 |
| REQ-P05-13 | Ubiquitous | Mọi bán kính không gian (guided, clarity, dehaze, texture) SHALL được định nghĩa theo **tỉ lệ cạnh dài** ảnh gốc và quy đổi theo level pyramid; ở level mà σ texture < 0,5 px, texture SHALL dùng σ kẹp 0,5 px (xấp xỉ, miễn chỉ tiêu preview-vs-export cho texture ở fit-screen). | Concept §2 Preview vs Export |
| REQ-P05-14 | Ubiquitous | Lớp nền N08/N10 ở L0/L1 SHALL tính **hệ số toàn ảnh ở độ phân giải giảm** (fast guided: lưới hệ số ≤ 2 MP) rồi áp theo tile; kết quả tile SHALL khớp full-frame (MT-1 ΔE00 mean ≤ 0,02, max ≤ 0,2). | P02 REQ tile, TC-INT-PIPE-009 |
| REQ-P05-15 | Ubiquitous | Kéo `shadows = +100` trên ảnh test bước sáng-tối (SYN-EDGE) SHALL không tạo overshoot/undershoot > **ΔL\* 3** (MT-1) so với mức plateau trong dải 2–64 px quanh biên (loại 2 px chuyển tiếp). | FR-023 |
| REQ-P05-16 | Ubiquitous | N10 SHALL hiện thực: **texture** = khuếch/giảm dải tần cao-trung (DoG σ₁ = 0,0002·LE, σ₂ = 4σ₁) có suy giảm ở biên mạnh; **clarity** = tương phản cục bộ midtone (guided base r = 0,025·LE, trọng số midtone); **dehaze** = dark channel prior + transmission tinh chỉnh bằng guided filter (dương) / thêm màn sương theo atmospheric light (âm). | FR-024, IMP-GPU-010 |
| REQ-P05-17 | State | WHILE `presence.skin_protect = true`, hiệu ứng **dương** của texture và clarity SHALL giảm 50% theo trọng số da `w_skin` (hue-band Oklab, plan §6); giá trị âm (làm mịn) không bị giảm. | P02 schema, Q-P05-08 |
| REQ-P05-17b | Ubiquitous | Saturation SHALL scale chroma OkLCh `C' = C·(1 + s/100)` (s = −100 → xám, L và h giữ); Vibrance SHALL scale `C' = C·(1 + v/100·(1 − min(C/0,25, 1))^1,5·(1 − 0,8·w_skin))`; vibrance +50 SHALL tăng chroma vùng da ≤ 8% (tương đối) trong khi saturation +50 tăng 50%. | FR-025, TC-UNIT-CURVE-012, -015 |
| REQ-P05-18 | Ubiquitous | **DRT v1** SHALL là `F(x) = M_in⁻¹ · T(M_in · x)` với `M_in` = inset về luminance (s = 0,12), `T` log-logistic từng kênh `T(x) = x^c/(x^c + k^c)`, c = 1,4, k chọn sao cho T(0,1845) = 0,1845; F SHALL khả nghịch giải tích trên [0, 1 − 2⁻¹⁰]³ (round-trip < 1e-5), đơn điệu, giữ xám trung tính (R=G=B), không tham số người dùng; thay đổi công thức ⇒ tăng `impl_version` (cache + golden). | plan §7, P04 REQ-P04-12/15 |
| REQ-P05-19 | Event | WHEN người dùng bấm Tự động (`edit.basic.auto`), `dev_auto_tone(sessionId)` SHALL trả patch đề xuất `{exposure.ev, tone.highlights, tone.shadows, tone.whites, tone.blacks, tone.contrast}` từ thống kê ℓ trên L3 (plan §8), xác định, ≤ 20 ms; UI áp patch thành **1 bước undo**; không đổi WB trừ khi cờ `include_wb` (Q-P05-04). | FR-026 |
| REQ-P05-20 | Ubiquitous | N08, N10, giai đoạn H, vib/sat và DRT SHALL có tham chiếu CPU; GPU vs CPU (MT-1) SHALL đạt ΔE00 **mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0** (×hệ số adapter); chuỗi WB+exposure+contrast+HL/Sh max ΔE00 ≤ 0,5 (TC-INT-PIPE-003); 0 NaN/Inf với đầu vào stress (âm nhỏ, 0, 2¹⁶). | Concept §3, TC-INT-PIPE-003, -019 |
| REQ-P05-21 | Ubiquitous | Tham số trung tính (wb as_shot, ev 0, tone/presence/vib/sat = 0) SHALL làm node N07/N08/N10 bị **bỏ qua** (cache key = input key) và kernel fused không đổi kết quả so với không fuse (ΔE00 < 0,05). | IMP-GPU-008, P02 |
| REQ-P05-22 | Ubiquitous | Mọi tham số P05 SHALL hỗ trợ trộn `Amount` (lerp tuyến tính giá trị tham số, P02); `temp_k` SHALL được lerp theo **mired** (1/T) thay vì K — P02 gán `x-literaw.amount = lerp_mired` cho `/wb/temp_k` (REQ-P02-42, CHG-007; đóng Q-P05-12). | FR-119, CHG-007 |
| REQ-P05-23 | Unwanted | IF ảnh không có `wb_as_shot` hợp lệ (0, NaN, âm) THEN as_shot SHALL dùng neutral của D65 qua mô hình camera và log `warn` `wb_as_shot_invalid`; không lỗi. | Hiến chương 4.3 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P05-01** (REQ-P05-01, -02, -03) — Given camera ảo (CM tổng hợp, D55 neutral), When temp 5500 K tint 0, Then m = (1,1,1) ± 1e-4; When temp 2000→50000 K (bước 50), Then m_B/m_R giảm đơn điệu; multipliers ↔ (temp, tint) round-trip ≤ 20 K (2000–20000 K), ≤ 1 tint.
  - Kiểm chứng: TC-UNIT-COLOR-001, -002, -003
- **AC-P05-02** (REQ-P05-04, -23) — Given RAW có `wb_as_shot`, When `mode = as_shot`, Then `wb_mul` = as-shot chuẩn hóa G = 1 (bit), `dev_wb_info` trả (temp, tint) mà khi set custom tái tạo m sai ≤ 0,5%; as-shot hỏng → D65 + warn.
  - Kiểm chứng: TC-UNIT-WB-001 (mới)
- **AC-P05-03** (REQ-P05-05) — Given SYN-WB (cảnh tổng hợp 12 illuminant 2500–10000 K, Duv ±0,01, có da + vùng màu bão hòa + vùng clip), When auto, Then sai số góc neutral median ≤ 3°, max ≤ 8°; 2 lần chạy bit-identical; da chiếm 40% khung không kéo lệch > 2°. Given AWB-REAL (≥ 50 ảnh, M), Then báo cáo median angular error.
  - Kiểm chứng: TC-GOLD-TONE-001
- **AC-P05-04** (REQ-P05-06, -07) — Given ảnh có thẻ xám (SYN-WB + 5 RAW thật), When chấm thẻ, Then ΔE00 thẻ vs xám trung tính < 2 (MT-1); chấm vùng clip → `E_INVALID_ARG`; ngoài biên → kẹp + `clamped = true`.
  - Kiểm chứng: TC-INT-TONE-001
- **AC-P05-05** (REQ-P05-08) — Given ảnh tuyến tính bất kỳ, When ev = +1 / −1 / +5, Then đầu ra N07 (f32) = 2× / 0,5× / 32× đầu vào, sai số tương đối < 0,5% (sau lưu RGBA16F); base_ev cộng đúng từ 4 nguồn.
  - Kiểm chứng: TC-UNIT-COLOR-013
- **AC-P05-06** (REQ-P05-09) — Given SYN-HL (cảnh có vùng clip 1/2/3 kênh trên nền màu, ground truth chưa clip), When `opposed`, Then trong vùng clip 1–2 kênh: hue Oklab lệch so GT median ≤ 10°, không pixel nào có kênh < giá trị trước; ngoài vùng clip + 8 px: bit-identical; `clip` → vùng clip trung tính (C Oklab ≤ 0,01); không có viền magenta (m_R > 1) trên highlight ở mọi chế độ ≠ off.
  - Kiểm chứng: TC-GOLD-TONE-002, TC-UNIT-TONE-001
- **AC-P05-07** (REQ-P05-10, -11) — Given ramp ℓ ∈ [−12, +10] EV phẳng (B = ℓ), When mọi tổ hợp lưới slider {−100, −50, 0, 50, 100}⁵, Then ánh xạ đơn điệu nghiêm ngặt (độ dốc ≥ 0,1; từng slider riêng ≥ 0,4); tất cả 0 → bit-identical; H −100 không sáng hơn; S +100 làm ℓ = −4 sáng thêm ≥ +1,5 EV và ℓ = +3 đổi ≤ 0,1 EV.
  - Kiểm chứng: TC-UNIT-CURVE-014, TC-UNIT-COLOR-014, TC-UNIT-TONE-002
- **AC-P05-08** (REQ-P05-15) — Given SYN-EDGE (bước −4/+2 EV, thẳng + tròn + cạnh chéo; độ phân giải 6000×4000 và L2), When shadows +100 / highlights −100 (guided và llf), Then overshoot/undershoot ≤ ΔL\* 3 (MT-1) trong dải 2–64 px quanh biên.
  - Kiểm chứng: TC-GOLD-TONE-003
- **AC-P05-09** (REQ-P05-12, -13, -14) — Given G1+G2 24MP, When render L0 full-frame vs tile 512 (halo theo §plan), Then ΔE00 mean ≤ 0,02, max ≤ 0,2; When so preview L2 (upsample) vs export L0 (downsample) cho tone/clarity/dehaze, Then MT-1 p95 ≤ 1,0 (Concept §3; texture miễn ở fit-screen, kiểm ở 1:1).
  - Kiểm chứng: TC-INT-PIPE-009, TC-INT-TONE-002
- **AC-P05-10** (REQ-P05-16, -17) — Given G2 chân dung (≥ 10 ảnh, mask da tham chiếu), When texture/clarity ±50/±100, dehaze ±50, Then hồi quy golden mean ≤ 0,15, p95 ≤ 0,5, SSIM ≥ 0,995 (04_GOLDEN); với skin_protect: biến thiên năng lượng dải texture trên da khi +100 ≤ 55% so với skin_protect off; −100 không đổi giữa on/off.
  - Kiểm chứng: TC-INT-PIPE-005, TC-GOLD-TONE-004
- **AC-P05-11** (REQ-P05-17b) — Given patch da (Oklab h 40–75°, C 0,05–0,10) và patch xám/bão hòa, When saturation −100, Then C = 0 (xám, L giữ ± 1e-4); When vibrance +50 vs saturation +50, Then ΔC/C da ≤ 8% vs 50%; da hue 15–35° (thang TC cũ) tăng ít hơn ngoài band; hue lệch ≤ 1°, ΔC da ≤ 1,5 (golden skin).
  - Kiểm chứng: TC-UNIT-CURVE-012, -015, TC-GOLD-TONE-005
- **AC-P05-12** (REQ-P05-18) — Given lưới 33³ ∈ [0, 1−2⁻¹⁰]³ và ramp xám 2⁻¹⁶…2⁸, When F rồi F⁻¹, Then round-trip < 1e-5; F(0,1845·(1,1,1)) = 0,1845 ± 1e-6; F đơn điệu theo xám; F(x) ∈ [0,1) cho x ≥ 0 trung tính; GPU vs CPU max |Δ| ≤ 2e-6.
  - Kiểm chứng: TC-UNIT-TONE-003
- **AC-P05-13** (REQ-P05-19) — Given AUTO-SET (≥ 50 ảnh đa dạng, có ảnh low-key cố ý), When auto, Then ≥ 80% ảnh được đánh giá nội bộ là cải thiện histogram (M); ảnh SYN-EXP (−3…+2 EV lệch) đưa log-average luminance về |ℓ_key| ≤ 0,5 EV; xác định; ≤ 20 ms; 1 undo.
  - Kiểm chứng: TC-INT-TONE-003
- **AC-P05-14** (REQ-P05-20, -21) — Given G1+G2+G6 + stress, When GPU (dgpu, igpu, software) vs CPU cho chuỗi N05→N10 + vib/sat + DRT, Then ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (×adapter); WB+exp+contrast+HL/Sh max ≤ 0,5; 0 NaN; tham số trung tính → node bỏ qua (span).
  - Kiểm chứng: TC-INT-PIPE-003, TC-INT-PIPE-019, TC-INT-TONE-004
- **AC-P05-15** (§5) — Given Tier A/B/C, When criterion 30 lần, Then thời gian theo bảng §5; slider Basic bất kỳ → frame p95 ≤ 16/33/60 ms (NFR-004); hồi quy > 10% chặn merge.
  - Kiểm chứng: TC-PERF-TONE-001, TC-PERF-TONE-002
- **AC-P05-16** (REQ-P05-22) — Given preset với Amount 50%, When áp, Then mọi tham số số = 0,5·preset (tone/presence/ev), temp_k theo mired: `1/T = ½(1/T₀ + 1/T₁)`.
  - Kiểm chứng: TC-UNIT-TONE-004

## 5. Ngân sách phi chức năng
GPU time p95 (30 lần). L2 = preview fit-screen 24MP (~1 500×1 000); L0 = 24MP. Tier theo NFR-025 / DEC-023. Phần N05+N06+N07 fused nằm trong ngân sách P04 (`color_base`); exposure/WB không thêm pass.

| Chỉ số | Tier A | Tier B | Tier C | Cách đo | TC |
|---|---|---|---|---|---|
| Slider Basic bất kỳ → frame present (24MP, fit) | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | e2e timestamp (NFR-004, FR-021) | TC-PERF-TONE-002 |
| Tổng GPU N05–N10 @L2 (mọi slider ≠ 0, guided) | ≤ 6 ms | ≤ 12 ms | ≤ 25 ms | criterion | TC-PERF-TONE-001 |
| N08 guided @L2 / @L0 | ≤ 1,5 / 10 ms | ≤ 4 / 30 ms | ≤ 12 / 120 ms | criterion | TC-PERF-TONE-001 |
| N08 llf @L2 / @L0 | ≤ 6 / 60 ms | ≤ 15 / 150 ms | ≤ 50 / 600 ms | criterion (IMP-GPU-009 "B ≤ 80 ms" — Q-P05-11) | TC-PERF-TONE-001 |
| N10 (texture+clarity+dehaze) @L2 / @L0 | ≤ 3 / 25 ms | ≤ 8 / 60 ms | ≤ 25 / 250 ms | criterion (FR-024: preview ≤ 50 ms) | TC-PERF-TONE-001 |
| Giai đoạn H `opposed` @L0 24MP / half-size | ≤ 4 / 1 ms | ≤ 10 / 3 ms | ≤ 40 / 10 ms | criterion | TC-PERF-TONE-001 |
| Vib/Sat (fn trong N11) | ≤ 0,1 ms @L2 | ≤ 0,3 ms | ≤ 1 ms | criterion | TC-PERF-TONE-001 |
| Auto WB / Auto tone (L3, CPU + readback) | ≤ 20 ms | ≤ 20 ms | ≤ 40 ms | criterion | TC-PERF-TONE-003 |
| Eyedropper → patch | ≤ 10 ms | | | criterion | TC-PERF-TONE-003 |
| VRAM tạm N08/N10 @L2 | ≤ 24 MB (guided), ≤ 48 MB (llf) | | | wgpu alloc counter | TC-PERF-TONE-001 |
| VRAM tạm theo tile 512² @L0 | ≤ 16 MB/tile; lưới hệ số toàn ảnh (N08 + clarity + dehaze, ≤ 1,5 MP × 24 B) ≤ 40 MB, tạm lúc dựng ≤ 48 MB | | | đo | TC-PERF-TONE-001 |
| CPU vs GPU (MT-1) | ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 | | | parity | TC-INT-TONE-004 |
| Hồi quy golden | WB/Exposure/Basic: mean ≤ 0,05, p95 ≤ 0,15, SSIM ≥ 0,999; Clarity/Texture/Dehaze: mean ≤ 0,15, p95 ≤ 0,5, SSIM ≥ 0,995; da ΔH ≤ 1°, ΔC ≤ 1,5 (04_GOLDEN) | | | golden | TC-GOLD-001…005, TC-GOLD-TONE-* |
| Halo FR-023 | ≤ ΔL\* 3 | | | golden | TC-GOLD-TONE-003 |

## 6. UX, i18n, tooltip, hướng dẫn
- Control dùng key có sẵn (04_TOOLTIP catalog, 4 trường vi/en): `edit.basic.{temperature, tint, exposure, contrast, highlights, shadows, whites, blacks, texture, clarity, dehaze, vibrance, saturation, auto}`.
- Key **chờ** (P02 `path-to-node.md` §3 — P05 cung cấp nội dung 4 trường vi/en): `edit.basic.wb_mode` (as-shot/auto/custom/picker), `edit.basic.highlight_recovery` (off/clip/opposed), `edit.basic.tone_method` (auto/guided/llf), `edit.basic.texture_skin_protect`. Mới: `edit.wb.picker` (eyedropper), `edit.wb.preset.{daylight, cloudy, shade, tungsten, fluorescent, flash}`, `edit.wb.picker_out_of_range` (toast), `common.error.wb_pick_clipped`.
- Preset WB (UI, không đổi schema): Daylight 5500 K/0, Cloudy 6500/+10, Shade 7500/+10, Tungsten 2850/0, Fluorescent 3800/+21, Flash 5500/0 — giá trị đề xuất, Content duyệt (Q-P05-05).
- Ánh xạ slider Nhiệt độ: thang hiển thị K, kéo theo vị trí tuyến tính **mired** trong [2000, 50000] với vùng 2000–12000 K chiếm ~80% hành trình (plan §2.5); bước 50 K (P02).
- Tooltip đề xuất bổ sung cho `edit.basic.texture_skin_protect` (vi): "Giảm một nửa độ sần khi tăng Kết cấu/Độ rõ trên vùng da; không ảnh hưởng khi làm mịn." — Content duyệt.
- Guide: `03-chinh-sua-co-ban#can-bang-trang`, `#phoi-sang-va-tone` (mới, đề xuất), `#chi-tiet-quang-hoc` (texture/clarity/dehaze).
- A11y: slider bàn phím (←/→ 1 bước, Shift ×10), double-click reset về neutral, eyedropper có thể hủy bằng Esc (U03).

## 7. Dữ liệu & hợp đồng
- `contracts/tone_types.rs` — `WbResolved`, `wb::{multipliers_from_temp_tint, temp_tint_from_multipliers, auto_wb}`, `WbInfo`, `WbPickRequest/Response`, `ExposureResolved`, `HighlightStage` trait + `HlMethod`, `ToneResolved`, `PresenceResolved`, `vibsat::{saturation, vibrance}`, `skin::SkinBand`, `drt::{DrtV1, forward, inverse}`, `AutoTonePatch`, struct GPU (bytemuck).
- `contracts/tone_uniforms.wgsl` — `DrtParams` (128 B, binding được P04 N18 dùng), `HlParams`, `ToneParams`, `PresenceParams`, `VibSatParams`, hàm WGSL `drt_forward/inverse`, `tone_delta`, `vibsat_apply`, `skin_weight`.
- `contracts/golden-manifest.json` — SYN-WB, SYN-HL, SYN-EDGE, SYN-EXP, SYN-SKIN, G1/G2/G6 subsets, AUTO-SET, ngưỡng.
- **Không thêm trường `DevelopParams`** (dùng `wb`, `exposure`, `tone`, `presence`, `vibrance`, `saturation` của P02 v1).
- IPC mới (SPEC-F04, cộng thêm): `dev_wb_info(sessionId) -> WbInfo{as_shot:{temp_k,tint}, auto:{temp_k,tint}|null}`, `dev_wb_pick(sessionId, x, y, radius) -> WbPickResponse{patch, clamped}`, `dev_auto_tone(sessionId, include_wb: bool) -> ParamPatch`.
- **Đã áp CHG-003 / CHG-007 (P02)**: `PathToNodeMap` `/exposure/hl_reconstruct` → N04 (giai đoạn H) thay vì N07; N07 halo 4 → 0 (đóng Q-P03-05); kiểu Amount `lerp_mired` cho `temp_k`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P01 (`wb_as_shot`, `BaselineExposure`), P02 (params, NodeExec, cache, tile), P03 (N04 + kênh A clip bits + hook H), P04 (CCT/xy, camera model, Oklab, ΔE00, MT-1, kernel `color_base`, N18), P07 (lắp vib/sat vào N11), P06 (dùng DRT encode/decode), F04 (IPC), M-spec (AI skin mask, khi có).
- **Vòng P04 ↔ P05**: DRT v1 do P05 sở hữu nội dung trong `literaw-color::drt`; T-P05-03/04 phải xong trước T-P04-06/10/13.
- Rủi ro thẩm mỹ: DRT v1 (c, s) và hệ số slider là **provisional** — tinh chỉnh bằng golden + review Imaging trước khi đóng băng (đổi sau 1.0 ⇒ tăng impl_version, ảnh cũ đổi màu → cần chiến lược process version, Q-P05-13).
- Rủi ro pháp lý: bằng sáng chế (guided filter, dark channel prior, local Laplacian) — Legal tra cứu (Q-P05-06); dataset AWB có license NC (Q-P05-07).
- Rủi ro kỹ thuật: LLF tốn VRAM/thời gian ở Tier C (fallback guided khi vượt ngân sách — có cảnh báo); halo guided ở biên cực mạnh; hiệu ứng texture không biểu diễn được ở fit-screen.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P05-01 — **Vị trí HL reconstruction**: P02 map `/exposure/hl_reconstruct` → N07 (working space), spec này (cùng Q-P03-05) chạy ở giai đoạn H cuối N04 (camera space + mặt nạ clip, độc lập WB người dùng → cache ★★). Cần CHG sửa P02 `path-to-node.md`. — Tech Lead + Imaging — trước Review. **Đã chốt (DEC-036, CHG-003).**
- [x] Q-P05-02 — **Vibrance/Saturation**: P02 gán vào N11 (P07). Spec này định nghĩa toán + WGSL fn, P07 lắp vào N11 **trước** HSL. P07 xác nhận thứ tự và quyền sở hữu TC-UNIT-CURVE-012/-015. — Imaging Lead (P07) — S4 → **Chốt 2026-12-17:** P07 lắp Vibrance/Saturation vào N11 trước HSL; P05 sở hữu toán + WGSL fn và TC-UNIT-CURVE-012/-015 giữ ở P05.
- [x] Q-P05-03 — **Vị trí DRT**: `02_IMAGE_PIPELINE` N09 và `03_COLOR_SCIENCE` §5 mô tả tone mapping ở các vị trí khác nhau; spec chốt: DRT chỉ ở N18 (+ encode/decode quanh N09). CHG cập nhật 2 tài liệu. — Imaging Lead — S3 → **Chốt 2026-12-17:** DRT chỉ ở N18 (+ encode/decode quanh N09); CHG cập nhật 02_IMAGE_PIPELINE N09 và 03_COLOR_SCIENCE §5.
- [x] Q-P05-04 — **FR-026 Auto tone** chưa có spec chủ: P05 nhận v0 thống kê; FR ghi "đặt exposure/contrast/WB" — có đổi WB không (mặc định không, cờ `include_wb`)? Phiên bản AI (v1) thuộc spec nào? — PO — S3 → **Chốt 2026-12-17:** Auto tone v0 thống kê, mặc định không đổi WB (cờ `include_wb`=false); bản AI (v1) thuộc spec AI sau 1.0.
- [x] Q-P05-05 — Preset WB (giá trị K/tint, tên) và cách hiển thị tint so LR: Duv = −tint/3000 cho tint ±150 ≈ Duv ∓0,05; chưa khớp số với XMP `Tint` của LR (L02 import XMP cần bảng chuyển đổi). — Imaging + L02 owner — S3 → **Chốt 2026-12-17:** Preset WB và Duv = −tint/3000 theo spec; bảng chuyển XMP `Tint` LR là việc của L02 (đo/hiệu chỉnh trong verification).
- [x] Q-P05-06 — **Bằng sáng chế**: guided filter (He et al.), dark channel prior (He et al. 2009), local Laplacian (Paris et al. 2011 / Aubry et al. 2014) — Legal tra cứu tình trạng tại thị trường phát hành; phương án dự phòng: dehaze theo veil luminance-percentile, base layer bằng bilateral grid. — Legal — S3 → **Chốt 2026-12-17:** Mặc định ship phương án dự phòng không dính bằng sáng chế (dehaze veil luminance-percentile, base layer bilateral grid); guided/DCP/LLF sau cờ cho tới khi Legal xác nhận (verification).
- [x] Q-P05-07 — Dataset AWB (Gehler-Shi re-processed, Cube+ — license phi thương mại/không rõ): chỉ dùng **đo nội bộ**, không ship, không train? Hay chỉ dùng SYN-WB + ảnh tự chụp. — Legal + QA — S3 → **Chốt 2026-12-17:** Dataset license không rõ chỉ dùng đo nội bộ, không ship, không train; ưu tiên SYN-WB + ảnh tự chụp.
- [x] Q-P05-08 — **skin_protect**: P02 mô tả "giảm 50% texture/clarity trên mask da" (cả hai chiều?). Spec chỉ giảm phần **dương** (làm mịn da là ý muốn). "Mask da" = hue-band (MVP) hay AI skin mask (M-spec) khi có? — Imaging + UX — S3 → **Chốt 2026-12-17:** Chỉ giảm phần dương (làm mịn da); mask da = hue-band Oklab ở MVP, AI skin mask khi M-spec có.
- [x] Q-P05-09 — **Hue-band da không thống nhất**: `03_COLOR_SCIENCE` §4.1 (Okhsl h 15–55°), `02_PIPELINE` N11 (20–50°), TC-UNIT-CURVE-010/015 (15–35°), Beauty model (Lab hue 42–55°); đo mẫu da sRGB thực tế cho Oklab h ≈ 40–76°. Spec dùng band Oklab tâm 58°, nửa rộng 22°, mềm 10° (plan §6) — IMP-COL-008 hiệu chỉnh trên 60 ảnh; QA cập nhật TC theo thang Oklab. — Imaging + QA — S3 → **Chốt 2026-12-17:** Dùng band Oklab tâm 58°, nửa rộng 22°, mềm 10°; IMP-COL-008 hiệu chỉnh trên 60 ảnh; QA cập nhật TC theo thang Oklab.
- [x] Q-P05-10 — `tone.method = auto`: spec chọn guided mọi Quality để tránh "nhảy" khi settle (đánh đổi chất lượng halo); phương án khác: llf ở Settled/Export. PO/UX chọn. — Imaging + UX — S3 → **Chốt 2026-12-17:** `tone.method = auto` dùng guided mọi Quality (không nhảy khi settle); llf là lựa chọn tường minh.
- [x] Q-P05-11 — IMP-GPU-009 "B LLF ≤ 80 ms" không ghi độ phân giải; spec đặt @L2 ≤ 15 ms, @L0 24MP ≤ 150 ms (Tier B). — Tech Lead — S2 → **Chốt 2026-12-17:** Giữ @L2 ≤ 15 ms, @L0 24MP ≤ 150 ms (Tier B); IMP-GPU-009 ghi rõ độ phân giải (Follow-up).
- [x] Q-P05-12 — P02 schema `temp_k` amount = `lerp` (tuyến tính K); spec yêu cầu lerp mired (đúng cảm nhận). Cần P02 thêm `amount: "lerp_mired"`. — Tech Lead (P02) — S2. **Đã chốt (CHG-007):** P02 có `lerp_mired`, `/wb/temp_k` dùng kiểu này.
- [x] Q-P05-13 — **Process version**: DRT/hệ số tone provisional; khi tinh chỉnh sau khi người dùng đã có sidecar, ảnh cũ sẽ đổi. Cần trường `process_version` trong sidecar (P13) hay đóng băng DRT trước beta? — PO + Tech Lead — S4 → **Chốt 2026-12-17:** Đóng băng DRT/hệ số trước Beta (S8) và thêm trường `process_version` trong sidecar P13 để ảnh cũ không đổi (Follow-up P13).
- [x] Q-P05-14 — FR-025 "không bão hòa da quá 8% so với Saturation +50": spec diễn giải = tăng chroma tương đối trên da ≤ 8% (khi saturation +50 tăng 50%). QA xác nhận. — QA + BA — S3 → **Chốt 2026-12-17:** Diễn giải: tăng chroma tương đối trên da ≤ 8% khi Saturation +50 (tăng 50%); QA xác nhận ở verification.
- [x] Q-P05-15 — FR-023 "halo > ΔL 3": spec định nghĩa overshoot MT-1 L\* trong dải 2–64 px quanh biên trên SYN-EDGE; QA xác nhận ảnh test & dải đo. — QA — S3 → **Chốt 2026-12-17:** Halo = overshoot MT-1 L* dải 2–64 px quanh biên trên SYN-EDGE (ΔL ≤ 3); QA xác nhận ảnh test.
- [x] Q-P05-16 — TC-INT-PIPE-005 dùng SSIM ≥ 0,995 cho clarity/texture/dehaze CPU vs GPU, trong khi Concept §3 dùng ΔE00 p95 ≤ 0,5 — spec kiểm cả hai. — QA — S2 → **Chốt 2026-12-17:** Kiểm cả hai: SSIM ≥ 0,995 và ΔE00 p95 ≤ 0,5 cho CPU vs GPU.
- [x] Q-P05-17 — Bảng base EV theo camera (non-DNG không có BaselineExposure): mặc định 0 làm ảnh một số máy tối hơn LR ~0,3–0,7 EV. Có hiệu chỉnh theo camera (dữ liệu tự đo) cho 1.0? — Imaging — S4 → **Chốt 2026-12-17:** Mặc định base EV = 0 cho non-DNG ở 1.0; bảng hiệu chỉnh theo camera (tự đo) để sau 1.0; ghi trong tài liệu người dùng.
- [x] Q-P05-18 — Đã đóng bởi DEC-157: không có bản H "nhanh"; giai đoạn H dùng **một** bản `opposed` ở mọi Quality (`hl_reconstruct` là enum, không kéo liên tục; N04 cache high trước pyramid nên chỉ tính lại khi đổi chế độ); REQ-P02-37 sửa tương ứng, P05 không cần REQ/AC mới. Ghi chú gốc: P02 REQ-P02-37 cho phép bản H "nhanh" ở `interactive` khi `hl_reconstruct = opposed` (khoá `quality` trong key) và giao P05 định nghĩa; spec này chưa có (chỉ một bản `opposed`). Chốt có cần bản nhanh (vd. trường ĉ ở 1/8 độ phân giải) hay dùng đúng một bản ở mọi Quality. — Imaging Lead — S3
