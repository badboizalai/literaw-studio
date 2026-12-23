---
id: SPEC-P04
title: Color pipeline — camera model (matrix DNG dual-illuminant / DCP), working space linear Rec.2020 (DEC-019), gamut compression, output transform + ICC (moxcms), phép đo ΔE00, CPU≈GPU
status: Approved
version: 0.3
owner: Imaging/Color Scientist (A/R) · Tech Lead (C) · QA (C) · Legal (C — DCP/ICC)
refs:
  fr: [FR-045, FR-049, FR-002, FR-006]
  us: [US-029, US-045, US-005]
  nfr: [NFR-004, NFR-034, NFR-035, NFR-038, NFR-039, NFR-061]
  adr: [ADR-005]
  dec: [DEC-019, DEC-023, DEC-012]
  depends: [SPEC-P01, SPEC-P02, SPEC-P03, SPEC-P05 (DRT v1, WB multipliers), SPEC-F02 (PreviewSink)]
---
# SPEC-P04 — Color pipeline

> Thuật ngữ: Concept Clarity §2 (**Working space = linear Rec.2020**, **Profile**, Scene-referred, Preview vs Export), §3 (ColorChecker ΔE00 mean ≤ 3 / max ≤ 6; CPU vs GPU ΔE00 p95 ≤ 0.5; preview vs export p95 ≤ 1.0). **DEC-019** (ghi đè `02_IMAGE_PIPELINE`/`03_COLOR_SCIENCE`/FR-049 đang ghi ProPhoto). Hiến chương 4.1–4.4, 8.1 (moxcms BSD-3/Apache; lcms2 MIT chỉ đối chiếu), 9.3 (không dùng thương hiệu gây nhầm). BOM §16 #3. Node: **N06** (Camera→Working, fused với N05 của P05), **N18** (Output transform — engine; cấu hình export ở P12), **N06-RGB** (nguồn không-RAW, REQ-P02-22).

## 1. Bối cảnh & mục tiêu
"Đẹp chuẩn Á" bắt đầu bằng **màu da đúng**: nếu ma trận camera đẩy da sang vàng/xanh lá, mọi preset sau đó phải "chữa cháy". Spec này định nghĩa **toán màu có thể kiểm chứng** từ dữ liệu cảm biến tới màn hình/tệp xuất:
1. **Camera model**: ma trận DNG (ColorMatrix/ForwardMatrix 2 illuminant, nội suy theo mired), ma trận LibRaw (1 illuminant), **DCP** người dùng (HueSatMap, LookTable) — không dùng/phân phối DCP Adobe.
2. **Working space linear Rec.2020 D65** (f32 tính, RGBA16F lưu) + **gamut compression** mềm cho màu camera ngoài Rec.2020 (không clip ngầm).
3. **Output transform N18**: DRT v1 (định nghĩa ở SPEC-P05) → gamut mapping Oklab giữ hue → mã hóa sRGB/Display P3/AdobeRGB/Rec.2020 hoặc ICC bất kỳ qua **moxcms** → lượng tử hóa + blue-noise dither.
4. **Nguồn RGB** (JPEG/TIFF/PNG…): ICC nhúng → working, nghịch đảo DRT để mặc định = ảnh gốc.
5. **Bộ đo chuẩn**: ΔE2000, Oklab, phép đo **MT-0** (đo màu cảnh, ColorChecker) và **MT-1** (đo parity/golden) dùng chung cho P03–P10.

## 2. Phạm vi
- Trong phạm vi:
  - Crate `literaw-color` (CPU, f64 cho dựng ma trận, f32 cho pixel): primaries/ma trận chuẩn (Rec.2020, sRGB, Display P3, AdobeRGB 1998, ProPhoto/ROMM, XYZ), Bradford CAT, xy↔XYZ, CCT↔xy (locus Planck; dùng chung với P05), nội suy ma trận DNG, camera neutral ↔ xy (lặp), dựng `cam_to_work`, Oklab/OkLCh, ΔE2000, MT-0/MT-1, gamut compression, gamut mapping, OETF/EOTF.
  - Parser DCP (`IIRC` TIFF) + áp HueSatMap/LookTable (1 hoặc 2 illuminant) theo DNG Specification; định dạng profile nội bộ `.lrprofile.json`; profile tích hợp `camera_matrix` và `vn_neutral` **v0** (= camera_matrix + LUT identity, chờ IMP-COL-006).
  - Node **N06** (CPU ref + WGSL, fused N05 WB của P05), **N18** engine (preview + export), **N06-RGB**.
  - moxcms: đọc ICC (nhúng trong ảnh RGB, màn hình, tệp đích), dựng transform, bake LUT 3D cho GPU; xuất bytes ICC để nhúng khi export (sRGB/P3/AdobeRGB/Rec.2020) — kiểm năng lực ở spike (Q-P04-05).
  - Lựa chọn **preview target** (`srgb` | `display-p3`) theo năng lực PreviewSink (F02); chế độ ICC màn hình chỉ cho native surface (Phase 5).
  - IPC: `dev_list_profiles`, `profile_import_dcp`; `RenderCtx.working_space = "rec2020_linear"`, `display_profile` (P02).
- **Ngoài phạm vi (Out of scope):**
  - WB temp/tint ↔ multipliers, auto WB, eyedropper (P05 — dùng hàm của P04); DRT (P05); tone curve (P06); HSL/grading (P07); LUT `.cube` & film sim (P08).
  - Dựng bộ profile `vn_neutral`/`vn_portrait_soft` từ chart (IMP-COL-006, `tools/profile-gen`) và profile theo hãng Standard/Vivid/Portrait (FR-045 nội dung) — P04 chỉ cung cấp engine + định dạng.
  - Soft-proof (v1, IMP-COL-009), HDR/Advanced Color Windows, ICC v4 perceptual intent qua bảng A2B/B2A cho **đích** export (Q-P04-06), cài đặt export (P12), CMYK.
  - DCP `ProfileToneCurve` (bỏ qua ở 1.0 — Q-P04-04), `DefaultBlackRender`.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P04-01 | Ubiquitous | Working space SHALL là **linear Rec.2020, white D65**, scene-referred, không kẹp (giá trị > 1 và âm nhỏ được phép); lưu RGBA16F, tính f32; `RenderCtx.working_space = "rec2020_linear"`; không cấu hình được ở 1.0 (không có `work_space` trong `settings.json` v2 — DEC-019, CHG-009). | DEC-019, Concept §2 |
| REQ-P04-02 | Ubiquitous | Ma trận chuẩn SHALL được **tính từ primaries + white** (f64) lúc build/khởi tạo, không chép hằng số tay; test so với giá trị công bố (sai số ≤ 1e-6). | TC-UNIT-COLOR-004, -005 |
| REQ-P04-03 | Ubiquitous | Chuyển white point SHALL dùng Bradford (D50↔D65 và xy_w→D50); round-trip D65→D50→D65 ΔE00 < 0.01. | 03_COLOR §1, TC-UNIT-COLOR-006 |
| REQ-P04-04 | Ubiquitous | Với DNG/DCP có 2 illuminant, `CM(T)`, `FM(T)` và bảng HSM SHALL được nội suy tuyến tính theo **mired** với trọng số `g = clamp((1/T − 1/T₂)/(1/T₁ − 1/T₂), 0, 1)`, `T₁ < T₂`; một illuminant → không nội suy. | 03_COLOR §2.2, DNG Spec, TC-UNIT-COLOR-015 |
| REQ-P04-05 | Ubiquitous | Hệ thống SHALL chuyển camera neutral ↔ xy bằng phép lặp điểm bất động (≤ 30 vòng, hội tụ |Δxy| < 1e-7); IF không hội tụ THEN SHALL dùng xy cuối + log `warn` (không lỗi). | DNG Spec "Mapping Camera Color Space to CIE XYZ" |
| REQ-P04-06 | Ubiquitous | Ma trận `cam_to_work(T)` cho dữ liệu **đã cân bằng WB** (đầu ra N05) SHALL: có ForwardMatrix → `M_XYZ→R2020 · CAT(D50→D65) · FM(T)`; không có → `M_XYZ→R2020 · CAT(xy_w→D65) · CM(T)⁻¹ · diag(CN)` rồi chuẩn hóa hàng Y; sao cho trắng cân bằng `(1,1,1)` ↦ `(1,1,1)` ± 1e-5 trong Rec.2020. | 03_COLOR §2.2, TC-UNIT-COLOR-004 |
| REQ-P04-07 | Ubiquitous | Nguồn ma trận SHALL theo ưu tiên: (1) DCP người dùng chọn (`profile.id = dcp:<hash>`), (2) DNG ColorMatrix/ForwardMatrix trong tệp, (3) LibRaw `cam_xyz` (1 illuminant D65). Profile `camera_matrix`/`vn_neutral` dùng (2)/(3). | 03_COLOR §2.1, P01 `ColorData` |
| REQ-P04-08 | Ubiquitous | N06 SHALL áp **gamut compression** mềm theo khoảng cách tới trục vô sắc trong Rec.2020 (ngưỡng t = 0.8, giới hạn L = 1.2, p = 1.2 — plan §3.4): màu có mọi kênh ≥ 0 và khoảng cách ≤ t SHALL không đổi (bit-identical); màu ngoài gamut đến L được nén về kênh ≥ 0, đơn điệu, không làm giảm kênh nào (CHG-011). | Hiến chương 4.3, 02 N06 |
| REQ-P04-09 | Event | WHEN `profile.id = dcp:<hash>` có HueSatMap/LookTable, N06 SHALL áp chúng trong HSV của **ProPhoto linear** (encoding sRGB-gamma cho trục V nếu tag Encoding = 1) với nội suy tam tuyến tính, hue quấn vòng; `profile.intensity` I SHALL trộn `c = c_matrix + (I/100)(c_dcp − c_matrix)` (I ∈ [0,200]). | DNG Spec HueSatMap, P02 `profile.intensity` |
| REQ-P04-10 | Unwanted | IF tệp DCP hỏng/không đúng camera (`UniqueCameraModel` khác, cảnh báo nhưng cho phép), thiếu ColorMatrix1, kích thước bảng > 90×30×30, hoặc parser vượt giới hạn THEN `profile_import_dcp` SHALL trả `E_INVALID_ARG{path:"dcp", reason}` (key `common.error.profile_invalid`), không crash; parser có fuzz target. | Hiến chương 12.2 |
| REQ-P04-11 | Ubiquitous | Hệ thống SHALL không đóng gói/không phân phối DCP của Adobe hay bên thứ ba; chỉ dùng DCP do người dùng nhập (lưu `%APPDATA%/LiteRAW/profiles/dcp/<blake3>.dcp`) và tôn trọng `ProfileEmbedPolicy` (không chép DCP vào preset/sidecar chia sẻ khi policy = 2 "embed never"). | 01_OSS §3 (Adobe DCP AVOID), 11-legal |
| REQ-P04-12 | Ubiquitous | N18 SHALL thực hiện, theo thứ tự: DRT v1 (SPEC-P05) → chuyển sang gamut đích → **gamut mapping Oklab** (giữ L và h, giảm C, knee k = 0.99 (CHG-0041), tìm biên bằng chia đôi 8 vòng) → OETF đích → lượng tử hóa (8-bit có blue-noise dither tĩnh; 16-bit làm tròn; float không dither). | 03_COLOR §1.1, 02 N18 |
| REQ-P04-13 | Ubiquitous | Đích chuẩn `srgb`, `display_p3`, `adobe_rgb`, `rec2020` SHALL tính giải tích trên GPU (ma trận + TRC); ICC tùy ý (màn hình/tệp) SHALL qua moxcms (relative colorimetric + BPC tắt) bake LUT 3D 65³ (dùng cho cả preview và export) nội suy tetrahedral; LUT vs moxcms trực tiếp ΔE00 mean ≤ 0.1, max ≤ 0.65 (CHG-0040). | FR-049, IMP-COL-003 |
| REQ-P04-14 | State | WHILE preview hiển thị qua WebView2 (PreviewSink MVP), N18 SHALL mã hóa vào không gian của canvas (`srgb` mặc định; `display-p3` khi sink báo hỗ trợ và màn hình wide-gamut) và **không** áp ICC màn hình (để WebView2 quản lý màu); WHERE PreviewSink là native surface, N18 SHALL áp ICC màn hình đọc từ Windows. | 01_ARCH §6.2, F02, Q-P04-07 |
| REQ-P04-15 | Event | WHEN mở ảnh RGB (JPEG/TIFF/PNG/HEIC/WebP), N06-RGB SHALL: ICC nhúng (thiếu → sRGB, tag CICP nếu có) → moxcms → linear Rec.2020 → `DRT⁻¹` (kẹp y ≤ 1 − 2⁻¹⁰) → working; với params mặc định, ảnh xuất cùng không gian SHALL khớp gốc ΔE00 max ≤ 0.5 (pixel trong gamut, 8-bit, bỏ dither). | FR-002, REQ-P02-22, TC-INT-PIPE-018 |
| REQ-P04-16 | Ubiquitous | Hệ thống SHALL cung cấp ΔE2000 (Sharma 2005), Oklab (Ottosson 2020) và phép đo **MT-0** (Lab D50 trực tiếp từ working, chuẩn hóa phơi sáng) và **MT-1** (`DRT v1 → XYZ D65 → Bradford D50 → Lab`) trong `literaw-color::measure` cho mọi spec dùng golden. | TC-UNIT-COLOR-010, -011, 04_GOLDEN §3 |
| REQ-P04-17 | Ubiquitous | N06 và N18 SHALL có tham chiếu CPU; GPU vs CPU (MT-1) SHALL đạt ΔE00 **mean ≤ 0.1, p95 ≤ 0.5, max ≤ 1.0** trên G1+G2+G6 (nới theo adapter-class). | Concept §3, TC-INT-PIPE-003 |
| REQ-P04-18 | Ubiquitous | Với ColorChecker 24 (MT-0, WB từ ô xám 20–23, phơi sáng khớp ô 19–24), profile `vn_neutral` (khi có IMP-COL-006) SHALL đạt ΔE00 **mean ≤ 3.0, max ≤ 6.0** dưới D50/D65 và StdA cho mỗi body trong bộ CC-RAW; `camera_matrix` SHALL được báo cáo (mục tiêu mean ≤ 4.0, max ≤ 9.0 — không gate). | Concept §3, FR-045, 03_COLOR §6, Q-P04-02 |
| REQ-P04-19 | Ubiquitous | Đầu ra N06/N18 SHALL không có NaN/Inf với đầu vào 0, âm nhỏ, > 1 (đến 2¹⁶), và màu laser (một kênh camera cực đại); `cbrt` âm dùng `sign·|x|^(1/3)`. | TC-UNIT-COLOR-012, TC-INT-PIPE-019 |
| REQ-P04-20 | Event | WHEN người dùng đổi `profile.id`, preview SHALL cập nhật ≤ 100 ms (Tier B, fit-screen) — chỉ N06 trở xuống tính lại; dựng profile/LUT DCP lần đầu ≤ 30 ms CPU, cache theo hash. | FR-045, REQ-P02-11 |
| REQ-P04-21 | Ubiquitous | Bytes ICC nhúng khi export SHALL là profile **do dự án sinh** (moxcms hoặc `tools/icc-gen`) cho sRGB/Display P3/AdobeRGB-compatible/Rec.2020, mô tả trung tính (vd. "LiteRAW sRGB"), license dự án — không nhúng ICC bên thứ ba có license không rõ; tên hiển thị AdobeRGB dùng "Adobe RGB (1998)-compatible" (Q-P04-08). | Hiến chương 8.1, 9.3 |
| REQ-P04-22 | Ubiquitous | Mỗi lần chạy N06/N18 SHALL tạo span `node{id, profile, target, ms}`; cache key N06 SHALL gồm hash camera model (ma trận + bảng DCP), N18 gồm `display_profile`/target/bit depth/dither. | REQ-P02-12, -19 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P04-01** (REQ-P04-01, -02, -03) — Given primaries chuẩn, When dựng ma trận, Then sRGB→XYZ khớp IEC 61966-2-1 (4 chữ số), `M·M⁻¹ = I` (< 1e-5), D65→D50→D65 ΔE00 < 0.01; ma trận Rec.2020 cho D65 white → `(1,1,1)` ± 1e-4.
  - Kiểm chứng: TC-UNIT-COLOR-004, -005, -006
- **AC-P04-02** (REQ-P04-04, -05) — Given DNG giả lập 2 illuminant (StdA 2856 K, D65 6504 K), When T = 2856 / 6504 / 4000 K, Then CM = CM1 / CM2 / nội suy (g theo mired, giá trị nằm giữa); AsShotNeutral → xy → CN round-trip |ΔCN| < 1e-6 trong ≤ 30 vòng; T ngoài [T₁,T₂] → kẹp.
  - Kiểm chứng: TC-UNIT-COLOR-015, TC-UNIT-COLOR-016
- **AC-P04-03** (REQ-P04-06, -07) — Given 3 nguồn (DNG có FM, DNG không FM, LibRaw `cam_xyz`), When dựng `cam_to_work` tại WB bất kỳ, Then `(1,1,1)` ↦ `(1,1,1)` ± 1e-5 và hàng Y tổng = 1; chọn nguồn đúng ưu tiên.
  - Kiểm chứng: TC-UNIT-COLOR-017
- **AC-P04-04** (REQ-P04-08) — Given 10⁵ màu ngẫu nhiên (trong và ngoài Rec.2020), When gamut compression, Then màu khoảng cách ≤ 0.8 không đổi (bit), đầu ra mọi kênh ≥ 0 cho d ≤ 1.2, hàm đơn điệu theo d, không kênh nào giảm (CHG-011).
  - Kiểm chứng: TC-UNIT-COLOR-018
- **AC-P04-05** (REQ-P04-09, -10, -11) — Given DCP tổng hợp do `tools/dcp-gen` sinh (1 & 2 illuminant, HSM 90×30×1, LookTable 36×8×16, encoding 0/1), When áp, Then kết quả khớp tham chiếu Python (`tools/dcp-ref`, viết từ DNG Spec) ΔE00 max ≤ 0.1; hue quấn 359°→0° liên tục; DCP hỏng/fuzz 10 000 mẫu → lỗi có kiểm soát; DCP không bao giờ có trong installer (`license-gate` kiểm).
  - Kiểm chứng: TC-UNIT-COLOR-019, TC-GOLD-COLOR-003, TC-INT-COLOR-002
- **AC-P04-06** (REQ-P04-12, -13) — Given gradient 16-bit và lưới 17³ màu working, When N18 tới sRGB/P3/AdobeRGB/Rec.2020 (giải tích) và qua ICC tương ứng (moxcms LUT), Then hai đường khớp ΔE00 max ≤ 0.65 / mean ≤ 0.1 trên màu trong gamut đích (CHG-0041); so lcms2 (đối chiếu) ΔE00 max ≤ 0.5 với profile matrix/TRC, profile mBA tổng hợp chỉ báo cáo (mục mở CHG-0040); màu trong gamut sau DRT không bị gamut-map đổi > ΔE00 0.3 (knee); màu ngoài gamut chỉ yêu cầu đường giải tích giữ hue Oklab lệch < 1° (TC-UNIT-COLOR-009 nâng cấp).
  - Kiểm chứng: TC-GOLD-COLOR-004, TC-UNIT-COLOR-009, TC-UNIT-COLOR-020
- **AC-P04-07** (REQ-P04-12) — Given ramp xám 16-bit tuyến tính, When xuất 8-bit có dither, Then không banding (bước ≤ 1 LSB, histogram không lỗ), 2 lần chạy bit-identical (dither tĩnh); OETF/EOTF round-trip sRGB < 1e-6, P3/ProPhoto < 1e-5.
  - Kiểm chứng: TC-UNIT-COLOR-007, -008, TC-UNIT-COLOR-021
- **AC-P04-08** (REQ-P04-14) — Given PreviewSink báo `display-p3` trên màn hình wide-gamut, When render, Then N18 target = `display_p3`, không áp ICC màn hình; patch sRGB đỏ (255,0,0) đo bằng colorimeter ΔE00 ≤ 2 so với kỳ vọng (thủ công, máy tham chiếu).
  - Kiểm chứng: TC-INT-COLOR-003 (M)
- **AC-P04-09** (REQ-P04-15) — Given bộ G6 (JPEG sRGB, TIFF 16-bit ProPhoto, PNG Display P3, HEIC, WebP) với params mặc định, When xuất cùng không gian gốc, Then ΔE00 max ≤ 0.5 (pixel trong gamut, bỏ dither) và ICC nhúng đúng; TIFF ProPhoto → sRGB có gamut mapping, hue da lệch ≤ 1°.
  - Kiểm chứng: TC-INT-PIPE-018, TC-GOLD-COLOR-005
- **AC-P04-10** (REQ-P04-16) — Given 34 cặp Sharma, When ΔE2000, Then sai số ≤ 1e-4; RGB→Lab→RGB 10⁵ mẫu ΔE < 1e-3; Oklab round-trip < 1e-6; MT-1 của ảnh xám trung tính 0.18 cho L\* = 49.5 ± 1.5.
  - Kiểm chứng: TC-UNIT-COLOR-010, -011, TC-UNIT-COLOR-022
- **AC-P04-11** (REQ-P04-17, -19) — Given G1+G2+G6 + ảnh stress (laser, 2¹⁶, âm), When chạy N05/N06/N18 GPU (adapter dgpu, software) vs CPU, Then ΔE00 mean ≤ 0.1, p95 ≤ 0.5, max ≤ 1.0 (×hệ số adapter); 0 NaN/Inf.
  - Kiểm chứng: TC-INT-PIPE-003 (phần màu), TC-INT-COLOR-001, TC-UNIT-COLOR-012, TC-INT-PIPE-019
- **AC-P04-12** (REQ-P04-18) — Given SYN-CC (ColorChecker phổ × camera ảo thỏa Luther + camera ảo phi-Luther, D65 & StdA), When `camera_matrix` với ma trận tối ưu least-squares, Then Luther ΔE00 max ≤ 0.5; phi-Luther mean ≤ 3.0. Given CC-RAW (≥ 6 body, D65 + StdA) và `vn_neutral` v1, Then mean ≤ 3.0, max ≤ 6.0 mỗi body × illuminant; báo cáo `camera_matrix`.
  - Kiểm chứng: TC-GOLD-COLOR-001, TC-GOLD-COLOR-002
- **AC-P04-13** (REQ-P04-20, -22) — Given ảnh 24MP Tier B đã render, When đổi profile `camera_matrix` → `dcp:<hash>`, Then frame mới ≤ 100 ms; span cho thấy N04 cache hit.
  - Kiểm chứng: TC-PERF-COLOR-002
- **AC-P04-14** (§5) — Given Tier A/B/C, When criterion 30 lần, Then thời gian GPU N06 / N18 trong bảng §5; hồi quy > 10% chặn merge.
  - Kiểm chứng: TC-PERF-COLOR-001
- **AC-P04-15** (REQ-P04-21) — Given export sRGB/P3/AdobeRGB/Rec.2020, When đọc ICC nhúng bằng lcms2 + moxcms, Then hợp lệ, primaries/TRC đúng (≤ 1e-4), mô tả không chứa thương hiệu bên thứ ba ngoài "compatible".
  - Kiểm chứng: TC-UNIT-COLOR-023

## 5. Ngân sách phi chức năng
GPU time p95 (30 lần); L2 = fit-screen preview 24MP (1 500×1 000); L0 = 24MP export. Tier theo NFR-025/DEC-023.

| Chỉ số | Tier A | Tier B | Tier C | Cách đo | TC |
|---|---|---|---|---|---|
| N05+N06 (matrix + gamut compress) @L2 | ≤ 0.2 ms | ≤ 0.4 ms | ≤ 1.5 ms | criterion GPU | TC-PERF-COLOR-001 |
| N05+N06 @L0 24MP | ≤ 1.5 ms | ≤ 4 ms | ≤ 15 ms | criterion | TC-PERF-COLOR-001 |
| + DCP HSM + LookTable @L2 / @L0 | ≤ 0.4 / 4 ms | ≤ 1 / 10 ms | ≤ 3 / 40 ms | criterion | TC-PERF-COLOR-001 |
| N18 (DRT + gamut map + encode + dither) @L2 | ≤ 0.5 ms | ≤ 1.5 ms | ≤ 5 ms | criterion | TC-PERF-COLOR-001 |
| N18 @L0 24MP | ≤ 3 ms | ≤ 8 ms | ≤ 30 ms | criterion | TC-PERF-COLOR-001 |
| N18 qua LUT ICC | ≤ 1.3× đường giải tích | | | criterion | TC-PERF-COLOR-001 |
| Dựng transform moxcms + bake LUT 65³ (CPU) | ≤ 150 ms (cache theo hash) | | | criterion | TC-PERF-COLOR-003 |
| Parse DCP + dựng bảng | ≤ 5 ms | | | criterion | TC-PERF-COLOR-003 |
| Đổi profile → frame (fit-screen) | — | ≤ 100 ms (FR-045) | — | e2e | TC-PERF-COLOR-002 |
| Bộ nhớ | DCP ≤ 1 MB/profile; LUT 65³ RGBA16F 2.2 MB; ma trận/uniform < 1 KB | | | đo | TC-PERF-COLOR-003 |
| ColorChecker `vn_neutral` | ΔE00 mean ≤ 3.0, max ≤ 6.0 (MT-0) | | | golden | TC-GOLD-COLOR-002 |
| CPU vs GPU | ΔE00 mean ≤ 0.1, p95 ≤ 0.5, max ≤ 1.0 (MT-1) | | | parity | TC-INT-COLOR-001 |
| ICC LUT vs moxcms / moxcms vs lcms2 | max ≤ 0.65 / ≤ 0.5 (matrix/TRC), mean ≤ 0.1 (CHG-0040) | | | golden | TC-GOLD-COLOR-004 |
| RGB nguồn round-trip mặc định | ΔE00 max ≤ 0.5 | | | golden | TC-GOLD-COLOR-005 |
| Hồi quy golden (cùng adapter) | WB/Exposure/Basic: mean ≤ 0.05, p95 ≤ 0.15, SSIM ≥ 0.999; Export ICC: mean ≤ 0.10, p95 ≤ 0.3 (04_GOLDEN §4) | | | golden | TC-GOLD-COLOR-006 |

## 6. UX, i18n, tooltip, hướng dẫn
- Control: `profile.id` (key có sẵn `edit.profile.camera`), `profile.intensity` (key **chờ** `edit.profile.intensity` — P02 path-to-node §3), nút "Nhập DCP…" `edit.profile.import_dcp` (mới, 4 trường), tên profile `edit.profile.name.{camera_matrix,vn_neutral,vn_portrait_soft}` (label + tooltip_short); lỗi `common.error.profile_invalid`, `common.error.icc_invalid` (mới, vi/en, DEC-011).
- Tooltip `edit.profile.import_dcp` (vi, đề xuất): "Dùng hồ sơ màu DCP bạn có bản quyền sử dụng. LiteRAW không kèm DCP của hãng khác." — nêu rõ trách nhiệm license (Hiến chương 9.3).
- Guide: `03-chinh-sua-co-ban#profile-va-lut` (mục "Profile máy ảnh, DCP, màu trên màn hình wide-gamut").
- Rào chắn thẩm mỹ: `vn_neutral` là mặc định chân dung; da (hue-band, MT-0) được báo cáo trong verification (trục C Beauty model: hue Lab 42–55°) — không gate ở P04.
- A11y: dropdown profile + nút nhập điều khiển bằng bàn phím (U03).

## 7. Dữ liệu & hợp đồng
- `contracts/color_types.rs` — `CameraColorModel`, `DngMatrices`, `CamToWork`, `Dcp`, `HsmTable`, `LrProfile`, `ProfileId`, `OutputTarget`, `PreviewTarget`, `IccTransformCache`, `measure::{mt0, mt1, delta_e_2000}`, IPC DTO.
- `contracts/color_uniforms.wgsl` — `ColorBaseParams` (N05+N06 fused), `OutputParams` (N18), binding.
- `contracts/lrprofile.schema.json` — định dạng profile nội bộ.
- `contracts/golden-manifest.json` — SYN-CC, CC-RAW, DCP-SYN, ICC set, G6.
- IPC mới (SPEC-F04 bổ sung, tương thích cộng thêm): `dev_list_profiles(sessionId) -> ProfileInfo[]`, `profile_import_dcp(path) -> ProfileId`. Không thêm trường `DevelopParams` (dùng `profile.id`, `profile.intensity` của P02).
- Đề xuất đổi pattern P02 `profile.id`: `adobe_standard` → `camera_matrix` (Q-P04-03).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P01 (`ColorData`, DNG matrices), P03 (đầu vào camera-native), **P05** (DRT v1 cho N18/MT-1, WB multipliers cho N05), F02 (PreviewSink color space), BOM #3 (moxcms, lcms2 dev), P11 (pool), P12 (export settings).
- **Vòng phụ thuộc P04 ↔ P05** (DRT nằm ở P05, phép đo MT-1 cần DRT): giải bằng crate `literaw-color::drt` do **P05 sở hữu nội dung**, P04 chỉ gọi (tasks: T-P05-03 trước T-P04-06, T-P04-13; T-P05-04 trước T-P04-10).
- Rủi ro pháp lý: DCP/ICC bên thứ ba, tên "Adobe" (9.3). Rủi ro kỹ thuật: năng lực moxcms (ghi ICC, LUT profile), WebView2 color management (Q-P04-07), sai khác vendor ở `pow`/`cbrt` (dùng xấp xỉ đa thức xác định cho cbrt trong Oklab — plan §3.7).
- Dữ liệu: CC-RAW cần chụp thật (IMP-COL-006); dataset độ nhạy phổ camera công khai có license chưa rõ → dùng camera ảo tự sinh.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P04-01 — **Working space**: DEC-019 chọn Rec.2020 linear nhưng ghi "chờ PO xác nhận Gate G0"; `02_IMAGE_PIPELINE` §2, `03_COLOR_SCIENCE` §1, FR-049, TC-UNIT-COLOR-004 (ProPhoto) chưa sửa. Cần PO ký G0 + CHG cập nhật các tài liệu. — PO + Imaging Lead — trước Review → **Chốt 2026-12-17:** Rec.2020 linear là working space (Gate G0 Q-01 đã chốt); ProPhoto bỏ. Docs/FR-049/TC-UNIT-COLOR-004 cập nhật qua CHG T-P04-21.
- [x] Q-P04-02 — **Ngưỡng ColorChecker mâu thuẫn**: Concept §3 (mean ≤ 3, max ≤ 6), FR-045 (≤ 4), 03_COLOR §6 (matrix ≤ 4/≤ 9; vn_neutral ≤ 3), NFR-035 (mean ≤ 2, p95 ≤ 5 so "pipeline tham chiếu LibRaw/darktable" — darktable là GPL, dùng làm chuẩn đo được nhưng không phải chân lý), IMP-COL-002 (≤ 4.0). Spec: gate Concept cho `vn_neutral`, báo cáo cho `camera_matrix`; đề nghị sửa NFR-035 thành so Lab tham chiếu chart. — QA + Imaging + BA — S2 → **Chốt 2026-12-17:** Gate Concept (mean ≤ 3, max ≤ 6) cho `vn_neutral`; `camera_matrix` chỉ báo cáo (≤ 4/≤ 9). NFR-035 đổi thành so Lab tham chiếu chart (darktable chỉ là tham chiếu phụ).
- [x] Q-P04-03 — `profile.id` pattern P02 có `adobe_standard` (03_COLOR dùng `adobe_standard_like`) → rủi ro thương hiệu (Hiến chương 9.3). Đề xuất `camera_matrix` (mặc định không LUT) — sửa schema P02 v1 trước khi đóng băng. — Imaging + Legal — S2 → **Chốt 2026-12-17:** Dùng `camera_matrix` (mặc định, không LUT); bỏ `adobe_standard`/`adobe_standard_like`. Sửa schema P02 v1 trước khi đóng băng (Follow-up).
- [x] Q-P04-04 — DCP `ProfileToneCurve` / `BaselineExposureOffset` / `DefaultBlackRender`: spec bỏ qua ToneCurve (DRT v1 thay thế), cộng `BaselineExposureOffset` vào base EV (P05). Chấp nhận khác LR? — Imaging Lead — S3 → **Chốt 2026-12-17:** Bỏ ProfileToneCurve (DRT v1 thay thế); cộng BaselineExposureOffset vào base EV; chấp nhận khác LR, ghi trong tài liệu người dùng.
- [x] Q-P04-05 — **moxcms**: xác minh (a) ghi ICC (encode) v2/v4, (b) đọc profile LUT-based (mAB/mBA) màn hình, (c) độ chính xác so lcms2. Spike 1 ngày (T-P04-08); fallback: `tools/icc-gen` tự sinh bytes ICC matrix/TRC + lcms2 runtime (MIT, BOM fallback). — Tech Lead — S2 → **Chốt 2026-12-17:** Mặc định ship moxcms; spike T-P04-08 là mục verification (encode v2/v4, đọc mAB/mBA, độ chính xác vs lcms2); fail → fallback `tools/icc-gen` + lcms2 runtime.
- [x] Q-P04-06 — Export ICC đích LUT-based với perceptual intent (máy in) — ngoài 1.0? — PO — S3 → **Chốt 2026-12-17:** Ngoài 1.0; export ICC đích LUT-based (perceptual) để sau 1.0, 1.0 chỉ matrix/TRC.
- [x] Q-P04-07 — **WebView2/Chromium có quản lý màu canvas theo ICC màn hình trên Windows không** (và với `colorSpace: 'display-p3'`)? Nếu không, N18 phải áp ICC màn hình ở chế độ MVP. Cần đo trong spike F02 bằng colorimeter. — Frontend Lead (F02) — S2 → **Chốt 2026-12-17:** Mặc định MVP: N18 áp ICC màn hình tự quản lý (không giả định WebView2 quản lý màu); đo bằng colorimeter trong spike F02 là mục verification, nếu WebView2 đúng thì bật đường tắt.
- [x] Q-P04-08 — Gọi tên "Adobe RGB (1998)" trong UI/ICC: dùng "AdobeRGB-compatible (1998)" theo thông lệ? — Legal — S3 → **Chốt 2026-12-17:** Dùng "AdobeRGB-compatible (1998)" trong UI/ICC; Legal xác nhận văn bản trước phát hành (cờ mặc định theo tên tương thích).
- [x] Q-P04-09 — P01 `ColorData` thiếu `AnalogBalance`, `CameraCalibration1/2`, `ProfileHueSatMap` nhúng trong DNG, `BaselineExposureOffset`. Spec giả định AB = CC = I; đề xuất P01 v0.2 bổ sung. — Tech Lead (P01) — S2 → **Chốt 2026-12-17:** Spec giữ giả định AB = CC = I; P01 v0.2 bổ sung AnalogBalance, CameraCalibration1/2, ProfileHueSatMap, BaselineExposureOffset (Follow-up).
- [x] Q-P04-10 — `TC-INT-PIPE-003` (WB+exposure+tone max ΔE ≤ 0.5) chặt hơn REQ-P04-17 (max ≤ 1.0) ở phần màu; spec giữ cả hai (TC cũ áp cho chuỗi P05). QA xác nhận. — QA — S2 → **Chốt 2026-12-17:** Giữ cả hai: TC-INT-PIPE-003 (max ΔE ≤ 0,5) áp cho chuỗi P05; REQ-P04-17 (≤ 1,0) cho khối màu P04. QA xác nhận khi review.
- [x] Q-P04-11 — Mã hóa Rec.2020 khi export: BT.1886 (γ 2.4) hay OETF BT.2020 (α 1.0993)? Spec đề xuất γ 2.4 cho ảnh tĩnh + ICC mô tả đúng. — Imaging — S3 → **Chốt 2026-12-17:** γ 2.4 (BT.1886) cho ảnh tĩnh Rec.2020; ICC mô tả đúng TRC.
- [x] Q-P04-12 — Nguồn dữ liệu phổ (ColorChecker reflectance, CIE illuminant/CMF) trong `tools/` (colour-science BSD-3 cung cấp) — Legal xác nhận dùng dữ liệu X-Rite/BabelColor cho test nội bộ. — Legal — S2 → **Chốt 2026-12-17:** Dữ liệu phổ chỉ dùng cho test nội bộ trong `tools/` (colour-science BSD-3), không ship; xác nhận Legal là mục verification.
