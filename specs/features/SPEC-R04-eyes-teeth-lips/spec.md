---
id: SPEC-R04
title: "Mắt (sáng lòng trắng + mống mắt, khử mạch đỏ, làm nét mắt), trắng răng, màu môi/độ bóng — toán màu Oklab có trần đo bằng CIELAB D50, chống 'mắt zombie / răng sứ', mặc định theo retouch level 0–3, theo từng mặt (face_ref), số đo cho R06, công bằng Monk"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging/Color Scientist (C — toán màu, trần Lab, golden) · Trend Curator + UX (C — mặc định level, BAP) · QA (C — bias Monk, red-flag checklist) · Content (C — tooltip)
refs:
  fr: [FR-097, FR-098, FR-099, FR-100, FR-101, FR-128, FR-129]
  us: [US-065, US-066]
  nfr: [NFR-004, NFR-012, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-013, BR-014, BR-015]
  imp: [IMP-RET-006, IMP-RET-007, IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-011, DEC-031, DEC-033, DEC-034, DEC-045, DEC-072, DEC-073, DEC-074, DEC-078, DEC-079, DEC-084, DEC-085, DEC-151]
  risk: [RISK-006, RISK-007]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-M03, SPEC-R01, SPEC-P02, SPEC-P04, SPEC-P11, SPEC-P13, SPEC-F05]
  consumers: [SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R04 — Mắt, răng, môi

> Thuật ngữ: Concept Clarity §2 (**Retouch**, **Mask**, **Guardrail**, **Retouch level 0–3**, Preview vs Export), §4.1 (trục B Tự nhiên, C Màu, D Trung thực), §4.3 BAP. Hiến chương 4.1–4.3 (float tuyến tính, CPU tham chiếu, gamut mapping tường minh), 7.1 (có giới hạn trên cho whitening), 7.3 (trước/sau, hoàn tác, cường độ), 7.4 (đa dạng da), 9 (clean-room), 10 (test trước). Quyết định ràng buộc: **DEC-073** (chỉnh trong Oklab, đo/ngưỡng trong CIELAB D50), **DEC-074** (thứ tự lớp: … `skin_tone` → **R04** → R05), **DEC-078** (tham số số nguyên 0–100 trong sidecar), **DEC-031/072** (gate bias Monk ≤ 5 điểm %, mục tiêu ≤ 3; chỉ số góc ≤ 1°), **DEC-033** (mask AI cache theo hash ảnh + model@version), **DEC-034** (CHG-002: `face_ref`), **DEC-045** (thống kê tính một lần, dùng chung preview/export), DEC-004 (mask Track A). Định nghĩa dùng chung (Oklab/CIELAB, `W_f`, `NG_σ`, `smoothstep`, thống kê bền MAD, ROI, giao thức Monk, hook R06): **SPEC-R01 `contracts/skin-common.md`** — không định nghĩa lại. Toán màu chi tiết và bảng trần: `contracts/feature-color-math.md`. Nguồn: `05_RETOUCH_ENGINE.md` §4, §7 (eye white cap); `09_BEAUTY_STANDARDS_CONTEXT.md` §2.5, §8; `04_TOOLTIP_CONTENT_CATALOG.md` §11 (`retouch.face.*`); `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md` (recipe R08_retouch_v1, red-flag "răng quá trắng xanh, mắt đèn pin").
>
> **Clean-room:** toán học dựng từ tài liệu công khai — Oklab (Ottosson 2020), CIELAB/CIEDE2000 (CIE 15; Sharma 2005), độ "đường" mạch máu theo trị riêng Hessian (Frangi et al. 1998), unsharp mask cổ điển, soft-clip tanh. Hành vi 亮眼/美牙 của PixCake, Meitu, Portraiture, Retouch4me chỉ được mô tả như kết quả quan sát (mức sáng, giữ ngà răng); không đọc/chép mã, model, preset hay binary của chúng.

## 1. Bối cảnh & mục tiêu
Sau da (R01–R03), retoucher ảnh viện/cưới làm "có thần" cho mắt và nụ cười: sáng lòng trắng, bớt mạch đỏ, mống mắt rõ hơn, răng bớt vàng, môi tươi (US-065). Đây cũng là nơi dễ "quá tay" nhất về màu: **mắt zombie / mắt đèn pin** (lòng trắng trắng xám, mống mắt sáng hơn tự nhiên, mất mạch máu hoàn toàn) và **răng sứ** (trắng tinh, ngả xanh, mất ngà, sáng hơn lòng trắng). R04 cung cấp ba lớp theo từng mặt — `eye_enhance`, `teeth_whiten`, `lip_color` — với toán màu xác định trong Oklab, **trần cứng đo bằng CIELAB D50** gắn trong thuật toán (không thể vượt bằng slider), mặc định theo retouch level, và số đo `FeatureMetrics` cho R06 cảnh báo (FR-129). Phép biến đổi chỉ dựa trên thống kê của chính vùng đó trên chính mặt đó, không dựa vào tông da, để hiệu lực tương đương trên mọi nhóm Monk.

Người hưởng lợi: retoucher ảnh viện (một click mức Vừa cho cả album), photographer cưới (răng/mắt tự nhiên khi in khổ lớn), khách hàng (vẫn là mình), người có mống mắt sáng/tối và mọi tông da (kết quả tương đương).

## 2. Phạm vi
- **Trong phạm vi:**
  - Lớp `eye_enhance` (mỗi mặt): `brighten` (lòng trắng + mống mắt), `vessel` (khử mạch đỏ lòng trắng), `detail` (làm nét mi/mống mắt) — FR-097, FR-098, FR-099.
  - Lớp `teeth_whiten` (mỗi mặt): `amount` (giảm vàng + tăng sáng có trần) — FR-100.
  - Lớp `lip_color` (mỗi mặt): `saturation`, `hue`, `gloss` — FR-101 (không bao giờ áp tự động).
  - Trần cứng theo vùng (Lab D50) + soft-clip; bảo vệ catchlight, đồng tử, lợi/lưỡi, viền môi; gamut mapping tường minh.
  - Mặc định theo retouch level 0–3 (phần R04 của `ret_apply_auto`), áp theo mặt đủ điều kiện, cap tự động theo level (R06 `limit`).
  - `FeatureMetrics` mỗi mặt cho G-12 của R06, BAP và báo cáo.
  - Preview ≈ export, tile không đường nối, CPU f32 tham chiếu + WGSL.
  - Kiểm thử: property (identity, trần), golden, công bằng Monk, BAP, hiệu năng, red-flag checklist.
- **Ngoài phạm vi (Out of scope):**
  - Mask mắt/mống mắt/lòng trắng/môi/răng/khoang miệng (SPEC-M04), landmark/IOD (SPEC-M03).
  - Quầng thâm dưới mắt (SPEC-R02), da quanh mắt/môi (R01–R03).
  - Đổi hình dạng mắt/môi/miệng (SPEC-R05 liquify), bao gồm thay đổi hình học mống mắt.
  - Hiển thị cảnh báo, ngưỡng theo ngữ cảnh, auto-limit (SPEC-R06); Context Profile UI (SPEC-L04); preset Amount 0–200 (SPEC-L01); batch theo nhóm người (SPEC-U08).
  - **Hoãn sau v1** khử mắt đỏ do flash ở đồng tử, đổi màu mống mắt, trang điểm AI, catchlight nhân tạo và chỉ báo chạm trần riêng trên slider. R06 sở hữu cảnh báo G-12 trong v1.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R04-01 | Ubiquitous | Mọi phép biến đổi R04 SHALL chạy trong **Oklab** (từ working linear Rec.2020 qua XYZ D65, `literaw-color`) theo `contracts/feature-color-math.md`; pixel SHALL được ghi lại chỉ khi trọng số × Δ khác 0, còn lại giữ nguyên bit đầu vào; mọi trần và chỉ số chấp nhận SHALL được đo trong CIELAB D50 (Bradford). | DEC-073, Constitution 4.1, FR-097 |
| REQ-R04-02 | Ubiquitous | Mỗi lớp R04 SHALL gắn với đúng một mặt qua `face_ref` (CHG-002) và lấy mask bằng `MaskRefine::mask_at(set, class, Some(&face_id), region, cancel)` qua A04 của SPEC-M04 (R8, `RenderRegion` mang level và ROI): `sclera_l/r`, `iris_l/r`, `eye_l/r` cho `eye_enhance`; `teeth`, `mouth_inner` cho `teeth_whiten`; `lip_upper`, `lip_lower` cho `lip_color` (viền `lips_outer` lấy từ polygon M03); mọi bán kính SHALL tính theo `IOD` của mặt đó (px ở mức render). | REQ-M04-07, REQ-M03-07, DEC-034 |
| REQ-R04-03 | Ubiquitous | Với `brighten` = b (s = b/100), lòng trắng SHALL được nâng sáng kiểu phơi sáng `L1 = L·2^(0,2·s)` rồi `L2 = max(L, min(SC(L1; 0,900; 0,931), L + 0,103·s))` theo hợp đồng §3.1, giữ hue, và giảm chroma về sàn `C' = C_fl + (C − C_fl)·(1 − 0,5·s)` với `C_fl = max(0,006; 0,35·median(C_sclera))` khi C > C_fl; catchlight SHALL không đổi theo cổng §3.1 của hợp đồng. | FR-097, 05_RETOUCH §4, §7 |
| REQ-R04-04 | Ubiquitous | Với cùng s, mống mắt SHALL được nâng `L2 = max(L, min(SC(L·2^(0,12·s·λ); 0,85; 0,931), L + 0,069·s))` có trọng số `smoothstep(0,30; 0,45; ρ)` theo khoảng cách chuẩn hóa ρ tới tâm mống mắt (đồng tử không sáng lên), không đổi a, b (không đổi màu mống mắt); sau áp, tương phản trung vị `L*_sclera − L*_iris` SHALL ≥ 85 % giá trị trước nếu tương phản trước dương, và SHALL không giảm nếu tương phản trước ≤ 0 (§3.2 của hợp đồng). | FR-097, 09_BEAUTY §8, Concept §4.1 trục D |
| REQ-R04-05 | Ubiquitous | Với `vessel` = v, hệ thống SHALL xác định trọng số mạch `w_v = α_sclera·smoothstep(1,0; 2,5; (a − ã)/σ̂_a)·(0,4 + 0,6·V)` (ã, σ̂_a = trung vị, 1,4826·MAD của a Oklab trên lòng trắng; V = độ "đường" Hessian đa thang σ ∈ {0,012; 0,025}·IOD trên kênh a, chuẩn hóa [0,1]) và áp `a' = a − 0,8·v'·w_v·(a − ã)`, `b' = b − 0,8·v'·w_v·(b − b̃)`, `L' = L + 0,6·v'·w_v·max(0, L̄_loc − L)` (v' = v/100, L̄_loc = NG_{0,05·IOD}(L) trên lòng trắng) — tối đa khử 80 % độ đỏ dư (luôn để lại ≥ 20 %). | FR-098, 04_TOOLTIP §11 |
| REQ-R04-06 | Ubiquitous | Với `detail` = d, hệ thống SHALL làm nét L trong dải mắt (`eye_l/r` giãn 0,15·IOD lên trên cho mi, 0,05·IOD các hướng khác): `L' = L + 0,8·(d/100)·(L − G_σ(L))`, σ = 0,008·IOD, rồi kẹp vào [min₅ₓ₅(L) − 0,005; max₅ₓ₅(L) + 0,005] (không halo); a, b không đổi. | FR-099 |
| REQ-R04-07 | Unwanted | IF không có `mouth_inner` khả dụng, diện tích mask `teeth` < 5 % `mouth_inner` hoặc `teeth.low_confidence` THEN hệ thống SHALL không áp `teeth_whiten` cho mặt đó (`teeth_not_visible` khi thiếu diện tích, `ai_low_confidence` khi thiếu tin cậy) và SHALL báo lý do qua i18n, không lỗi. | REQ-M04-11, REQ-M04-08 |
| REQ-R04-08 | Ubiquitous | Với `teeth_whiten.amount` = t (s = t/100), trên trọng số răng `w_t = α_teeth_eroded·(1 − smoothstep(ã + 2σ̂_a; ã + 4σ̂_a; a))` (loại lợi/lưỡi/môi), hệ thống SHALL áp `L2 = max(L, min(SC(L·2^(0,17·s); 0,88; 0,931), L + 0,086·s))` theo hợp đồng §3.5 và giảm vàng `b' = b_fl + (b − b_fl)·(1 − 0,6·s)` với `b_fl = max(0,006; 0,35·b̃_teeth)` khi b > b_fl, `a' = a·(1 − 0,3·s)` khi a > 0; IF `b̃_teeth` ≤ 0,006 THEN b SHALL không đổi (không bao giờ đẩy răng sang xanh). | FR-100, BR-013, 05_RETOUCH §4 |
| REQ-R04-09 | Ubiquitous | Ở mọi giá trị slider (kể cả 100), thay đổi do R04 SHALL tuân theo **trần cứng** (`feature-color-math.md` §5): lòng trắng L*₉₅ ≤ 92, ΔL* trung bình ≤ +12, C*ab trung bình ≥ max(2; 0,35·C*ab trước); răng L*₉₅ ≤ 92, ΔL* trung bình ≤ +10, b* trung bình ≥ max(3; 0,35·b* trước) khi b* trước > 3, h_ab trung bình ∈ [60°; 105°] khi C*ab ≥ 3; mống mắt ΔL* trung bình ≤ +8; khử mạch để lại ≥ 20 % độ đỏ dư. Nếu ảnh vào đã vượt một giới hạn, giữ nguyên hoặc giảm độ vi phạm theo §5, kể cả khi lớp bị tắt, mask rỗng hoặc slider bằng 0. | Constitution 7.1, BR-013, FR-100, DEC-079, 09_BEAUTY §8 |
| REQ-R04-10 | Ubiquitous | Với `lip_color` {`saturation` ∈ [−100,100], `hue` ∈ [−100,100], `gloss` ∈ [0,100]}, hệ thống SHALL áp trong mask môi `C' = C·(1 + 0,4·sat/100)`, `h' = h + 20°·hue/100`, độ bóng `L' = L + 0,08·(g/100)·H·(1 − L)`, `C'' = C'·(1 − 0,5·(g/100)·H)` với `H = smoothstep(0; 2σ̂_d; L − NG_{0,1·IOD}(L))` trên môi; pixel ngoài `lips_outer` giãn 0,01·IOD SHALL không đổi (rò ≤ 1 % diện tích môi). | FR-101, 04_TOOLTIP §11 |
| REQ-R04-11 | Unwanted | IF màu sau biến đổi ra ngoài gamut working (có kênh RGB tuyến tính < 0) THEN hệ thống SHALL giảm chroma theo L, h cố định bằng chia đôi 12 bước hoặc giảm Δ khi cần giữ a, b mống mắt, theo hợp đồng §3.7 và §5. | Constitution 4.3 |
| REQ-R04-12 | Event | WHEN `ret_apply_auto` được gọi với `level: 'light' / 'natural' / 'studio'` (IPC enum theo R01), hệ thống SHALL tạo/cập nhật mỗi mặt đủ điều kiện các lớp `eye_enhance` và `teeth_whiten` có `auto:true` theo bảng mặc định §6.1 (mức 0 dùng `ret_layer_delete` cho lớp tự động trong lựa chọn; `lip_color` chỉ chỉnh tay) và SHALL chuyển tham số qua `GuardrailEngine::limit` của SPEC-R06 với nguồn `auto` trước khi ghi. | Concept §4.2, BR-008, FR-128, IMP-RET-011 |
| REQ-R04-13 | State | WHILE mask liên quan có `low_confidence`, `MaskSet.capability = None` hoặc mặt có cờ `profile`/`too_small`, `ret_apply_auto` SHALL bỏ qua lớp tương ứng và trả lý do. `ret_layer_upsert` thủ công SHALL chấp nhận mắt/môi có mask khả dụng nhưng tin cậy thấp, kèm thông báo info. Răng tiếp tục tuân REQ-R04-07. Lớp đã lưu có mask thiếu hoặc mặt không ghép được SHALL giữ dữ liệu và cho kết quả identity. | REQ-M04-08, REQ-M03-07, Constitution 7.4 |
| REQ-R04-14 | Event | WHEN tham số lớp R04 đổi hoặc `ret_get_metrics` được gọi, hệ thống SHALL tính nền và cung cấp `FeatureMetrics` của phiên bản hiện tại qua `ret_get_metrics` cho R06 theo hợp đồng toán màu §6–7. Khi thiếu số đo, điều kiện G-12 tương ứng được bỏ qua theo R06. | FR-129, IMP-RET-010 |
| REQ-R04-15 | Ubiquitous | Hệ thống SHALL tính thống kê vùng (trung vị, MAD, p97, V) **một lần** trên ROI mắt/miệng ở độ phân giải giảm (cạnh dài ROI ≤ 512 px) và dùng chung preview/export; preview vs export cùng kích thước SHALL ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98, tile vs full-frame ΔE00 max ≤ 0,1. | DEC-045, NFR-039 |
| REQ-R04-16 | Ubiquitous | Hệ thống SHALL có hiện thực CPU f32 tham chiếu cho mọi phép R04; WGSL SHALL khớp CPU (ΔL, Δa, Δb p99 ≤ 2e-4); cùng đầu vào + mask cache SHALL cho kết quả bit-identical giữa hai lần chạy trên cùng thiết bị. | Constitution 4.2, NFR-034, DEC-033 |
| REQ-R04-17 | State | WHILE người dùng kéo slider R04 (thống kê đã cache), phần R04 trong frame preview SHALL ≤ 2 ms Tier B (mỗi mặt) và frame tổng SHALL đạt p95 ≤ 16/33/60 ms (Tier A/B/C). | NFR-004, DEC-023 |
| REQ-R04-18 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (4 nhóm, `skin-common.md` §7) trên chỉ số hiệu quả tương đối (ΔL* lòng trắng / ΔL* trần đạt được, % khử đỏ, % giảm vàng răng): chênh giữa các nhóm SHALL ≤ 5 điểm % (gate) / mục tiêu ≤ 3; chênh Δh mống mắt SHALL ≤ 1°; BAP SHALL không có nhóm nào thấp hơn trung bình > 0,5 điểm ở trục "tự nhiên". | DEC-031, DEC-072, Constitution 7.4 |
| REQ-R04-19 | Ubiquitous | Lớp R04 SHALL lưu trong `retouch.layers[]` theo `contracts/eye_mouth.schema.json` (tham số số nguyên, `face_ref`, tham chiếu mask không nhúng pixel), theo thứ tự `eye_enhance` → `teeth_whiten` → `lip_color` sau `skin_tone` và trước lớp R05; mọi lớp có `enabled`, `opacity` (một chạm tắt, so sánh trước/sau). | DEC-074, DEC-078, BR-015, Constitution 7.3 |
| REQ-R04-20 | Ubiquitous | Mọi control R04 SHALL có key i18n 4 trường (DEC-007) dưới `retouch.face.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), điều khiển được bằng bàn phím, có aria-label; văn bản SHALL không gắn màu da/mắt với "đẹp/xấu". | Constitution 5–6, 11, NFR-051, NFR-054, NFR-056 |
| REQ-R04-21 | Ubiquitous | Thống kê màu vùng mắt/răng/môi và toạ độ SHALL chỉ tồn tại cục bộ trong bộ nhớ phiên; log SHALL không chứa toạ độ, thống kê màu, đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R04-01** (REQ-R04-01, REQ-R04-19)
  - Given ảnh bất kỳ, lớp R04 với mọi slider = 0 hoặc mask α = 0 hoặc `enabled = false`, When render CPU và GPU, Then đầu ra bit-identical với đầu vào; Given `detail` = 0, Then a, b mọi pixel đổi chỉ do `brighten`/`vessel` (kiểm theo từng tham số riêng lẻ).
  - Kiểm chứng: TC-UNIT-FEAT-001, TC-UNIT-FEAT-002, TC-GOLD-FEAT-002
- **AC-R04-02** (REQ-R04-02, REQ-R04-15)
  - Given ảnh 2 mặt và layer `eye_enhance` gắn `face_ref` mặt 2, When render, Then mặt 1 không đổi (ΔE00 max ≤ 0,01); cùng cảnh ở 24MP và 61MP cho ΔL* trung bình lòng trắng lệch ≤ 0,5; preview vs export p95 ≤ 1,0, SSIM ≥ 0,98, tile vs full max ≤ 0,1.
  - Kiểm chứng: TC-INT-FEAT-001, TC-GOLD-FEAT-001
- **AC-R04-03** (REQ-R04-03, REQ-R04-09)
  - Given SYN-EYE (lòng trắng L* 60/75/88, C*ab 4–12, mạch đỏ tổng hợp, catchlight) và `brighten` 0…100 bước 10, When đo Lab D50, Then ΔL* trung bình đơn điệu không giảm theo b và ≤ +12; L*₉₅ ≤ 92; C*ab trung bình ≥ max(2; 0,35·C*ab trước); Δh_ab trung bình ≤ 1°; pixel catchlight đổi ≤ 1e-6.
  - Kiểm chứng: TC-UNIT-EYE-001, TC-UNIT-EYE-002, TC-GOLD-EYE-001
- **AC-R04-04** (REQ-R04-04)
  - Given SYN-EYE mống mắt nâu (L* 30), xanh (L* 55), rất tối (L* 15) và `brighten` = 100, When render, Then ΔL* mống mắt ≤ +8, vùng ρ < 0,30 đổi ≤ 1e-6, a, b mống mắt đổi ≤ 1e-6, tương phản sclera–iris sau ≥ 0,85 × trước (trường hợp mống mắt xanh kích hoạt thu nhỏ hệ số).
  - Kiểm chứng: TC-UNIT-EYE-003, TC-GOLD-EYE-001
- **AC-R04-05** (REQ-R04-05, REQ-R04-09)
  - Given SYN-EYE với mạch đỏ biết trước (độ đỏ dư Δa* = 8) và nền lòng trắng không mạch, When `vessel` = 100, Then độ đỏ dư trên mạch giảm 70–80 % (≥ 20 % còn lại), nền không mạch đổi ΔE00 ≤ 0,5; bộ G3 có mắt đỏ (≥ 10 ảnh): độ đỏ dư trung bình giảm ≥ 50 % ở `vessel` = 70.
  - Kiểm chứng: TC-UNIT-EYE-004, TC-GOLD-EYE-001
- **AC-R04-06** (REQ-R04-06)
  - Given SYN-EYE có mi (đường mảnh tối) và `detail` = 100, When render và đo tổng bình phương Laplacian 4 lân cận của L trên vùng mi (sau/trước − 1) trên IOD 80–800 px (CHG-0094), Then mi phân giải rõ (mi ≥ 2 px, độ mờ quang học σ ≤ 0,5 px) tăng ≥ +40 %, mi mảnh hoặc mờ hơn (mi 1 px hoặc 0,5 < σ ≤ 1 px) tăng ≥ +10 % (bỏ cận trên 80 %), overshoot so với min/max 5×5 ≤ 0,005 L (không halo), ngoài dải mắt không đổi; TC-GOLD-EYE-001 kiểm tra trực quan chống làm nét quá tay ở IOD 400–800 px.
  - Kiểm chứng: TC-UNIT-EYE-005, TC-GOLD-EYE-001
- **AC-R04-07** (REQ-R04-07, REQ-R04-13)
  - Given ảnh ngậm miệng (teeth < 5 % mouth_inner), mặt `low_confidence` và mặt nghiêng `profile`, When gọi `ret_apply_auto` với `level:'natural'`, Then không có lớp `teeth_whiten` cho mặt ngậm miệng (`teeth_not_visible`), không có lớp tự động tương ứng cho mask low_confidence hoặc mặt profile (lý do theo lớp và mặt có key i18n); upsert mắt thủ công có mask tin cậy thấp thành công kèm info; răng tin cậy thấp giữ nguyên pixel.
  - Kiểm chứng: TC-INT-FEAT-002
- **AC-R04-08** (REQ-R04-08, REQ-R04-09)
  - Given SYN-TEETH (răng L* 70/80/88, b* 8–25; lợi a* cao; răng đã ngả xanh b* = −1) và `amount` 0…100, When đo Lab D50, Then L*₉₅ ≤ 92, ΔL* trung bình ≤ +10, b* trung bình ≥ max(3; 0,35·b* trước) khi b* trước > 3, h_ab ∈ [60°; 105°] với răng ban đầu trong dải và C*ab ≥ 3, vùng lợi đổi ΔE00 ≤ 1,0; kênh b Oklab của răng ngả xanh trong fixture giữ nguyên; G3 (≥ 20 ảnh cười) ở `amount` = 50: b* giảm 20–35 %, ΔL* +3…+7.
  - Kiểm chứng: TC-UNIT-TEETH-001, TC-GOLD-TEETH-001
- **AC-R04-09** (REQ-R04-10, REQ-R04-11)
  - Given SYN-LIP và 20 ảnh G3, When `saturation` ±100, `hue` ±100, `gloss` 100, Then khi đo riêng saturation và hue trên mẫu Oklab trong gamut, lõi mask đạt chroma ×[0,6; 1,4] (± 0,01) và Δh = ±20° (± 0,5°), rò ra ngoài `lips_outer ⊕ 0,01·IOD` ≤ 1 % diện tích môi, không pixel RGB tuyến tính âm (gamut map), ΔL do gloss ≤ 0,08.
  - Kiểm chứng: TC-UNIT-LIP-001, TC-GOLD-LIP-001
- **AC-R04-10** (REQ-R04-12)
  - Given Context Profile `wedding` (level 2) và `corporate` (level 1), When gọi `ret_apply_auto` với `natural` và `light` tương ứng cho ảnh 3 mặt cười, Then mỗi mặt có `eye_enhance`, `teeth_whiten` tham số đúng bảng §6.1, `auto:true`, không có `lip_color`; R06 mock nhận lời gọi `limit(source=auto)` trước khi ghi; gọi lại thay thế lớp `auto:true`, không đụng lớp người dùng.
  - Kiểm chứng: TC-INT-FEAT-003
- **AC-R04-11** (REQ-R04-14)
  - Given R06 mock, When đổi từng slider, Then `FeatureMetrics` của đúng mặt và phiên bản có các trường hợp đồng §6, `cap_hits` chứa `sclera_l_max`/`teeth_l_max` khi soft-clip hoạt động > 5 % pixel; R04 không phát cảnh báo UI.
  - Kiểm chứng: TC-INT-FEAT-004
- **AC-R04-12** (REQ-R04-16)
  - Given G3 + SYN-EYE/TEETH/LIP, When so CPU f32 và GPU (3 adapter-class), Then ΔL, Δa, Δb p99 ≤ 2e-4; so golden ΔE00 mean ≤ 0,20, p95 ≤ 0,6, SSIM ≥ 0,99 (bảng golden "Skin smooth / retouch", recipe R08_retouch_v1); hai lần chạy cùng thiết bị bit-identical.
  - Kiểm chứng: TC-GOLD-FEAT-002, TC-UNIT-FEAT-003
- **AC-R04-13** (REQ-R04-17)
  - Given 24MP 1 mặt và 61MP 6 mặt, máy Tier A/B/C, When kéo `brighten` 100 lần, Then phần R04 ≤ 2 ms/mặt Tier B, frame p95 ≤ 16/33/60 ms; thống kê lần đầu ≤ 8 ms/mặt Tier B; export 24MP phần R04 ≤ 0,15 s Tier B.
  - Kiểm chứng: TC-PERF-FEAT-001
- **AC-R04-14** (REQ-R04-18)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm, thiếu → "không đủ dữ liệu", không tính đạt), When áp mặc định level 1–3, Then chênh hiệu quả tương đối (lòng trắng, khử đỏ, giảm vàng) ≤ 5 điểm % (báo cáo so mục tiêu 3), chênh Δh mống mắt ≤ 1°, CI95 bootstrap; BAP không nhóm nào thấp hơn trung bình > 0,5 ở trục tự nhiên; red-flag checklist (mắt đèn pin, răng trắng xanh) 0 lỗi trên 60 ảnh BAP ở mặc định.
  - Kiểm chứng: TC-GOLD-FEAT-003, TC-E2E-FEAT-001
- **AC-R04-15** (REQ-R04-20)
  - Given locale vi/en, When CI i18n + tooltip lint, Then mọi control R04 có 4 trường, tooltip ngắn ≤ 80 ký tự, Tab/phím mũi tên điều khiển được, aria-label đọc được với NVDA.
  - Kiểm chứng: TC-E2E-FEAT-002
- **AC-R04-16** (REQ-R04-21)
  - Given log `trace` + proxy đếm mạng, When áp level 3 cho 20 ảnh, Then 0 byte mạng; log không chứa toạ độ, trung vị màu vùng, đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-FEAT-005

## 5. Ngân sách phi chức năng
Mức chấp nhận v1, chờ đo TC-PERF-FEAT-001. Không nới ngưỡng qua rollout. Ảnh 24MP, 1 mặt IOD ≈ 400 px gốc, p95, mask đã cache.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Phần R04 trong frame preview (3 lớp, mỗi mặt) | ≤ 1 ms | ≤ 2 ms | ≤ 5 ms | ≤ 15 ms | TC-PERF-FEAT-001 |
| Thống kê lần đầu (ROI ≤ 512, Hessian V) mỗi mặt | ≤ 4 ms | ≤ 8 ms | ≤ 20 ms | ≤ 30 ms | TC-PERF-FEAT-001 |
| Export 24MP (phần R04, tile) | ≤ 0,06 s | ≤ 0,15 s | ≤ 0,4 s | ≤ 0,6 s | TC-PERF-FEAT-001 |
| `FeatureMetrics` mỗi mặt | ≤ 1 ms | ≤ 2 ms | ≤ 4 ms | ≤ 5 ms | TC-PERF-FEAT-001 |
- **VRAM:** thống kê + V f16 trên ROI ≤ 512² ⇒ ≤ 2 MB/mặt; đỉnh R04 ≤ 32 MB @61MP 16 mặt (trong NFR-018).
- **Chất lượng:** golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99; tile vs full max ≤ 0,1; preview vs export p95 ≤ 1,0; CPU vs GPU p99 ≤ 2e-4.
- **Thẩm mỹ:** trần cứng REQ-R04-09 trên từng vùng đo (AC bằng tổng hợp + G3); BAP §4.3; bias Monk ≤ 5 điểm % (DEC-031).

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định v1 theo retouch level (kiểm chứng bằng BAP)
| Level | `eye_enhance` brighten / vessel / detail | `teeth_whiten` amount | `lip_color` | Trần tự động (R06 `limit`, nguồn auto/preset/sync/natural) |
|---|---|---|---|---|
| 0 | (không lớp) | (không lớp) | — | 0 |
| 1 | 10 / 25 / 0 | 15 | không tự động | brighten ≤ 20, vessel ≤ 40, detail ≤ 15, teeth ≤ 25 |
| 2 | 20 / 40 / 15 | 25 | không tự động | brighten ≤ 35, vessel ≤ 60, detail ≤ 30, teeth ≤ 40 |
| 3 | 30 / 50 / 25 | 35 | không tự động | brighten ≤ 50, vessel ≤ 70, detail ≤ 40, teeth ≤ 55 |
- Slider thủ công: `brighten`, `vessel`, `detail`, `amount` 0–100 (bước 1); `saturation`, `hue` −100…100; `gloss` 0–100. Người dùng kéo vượt trần tự động được (Constitution 7.1 "mức mạnh do người dùng chủ động"); **trần cứng** REQ-R04-09 nằm trong thuật toán — slider 100 đã là mức tối đa an toàn, không cần chặn thêm.
- Trước/Sau giữ `\`, tắt từng lớp, opacity (Constitution 7.3).
### 6.2 i18n & tooltip
- Dùng các key vi/en đã có `retouch.face.eye_brighten` → `brighten`, `eye_redness` → `vessel`, `eye_enhance` → `detail`, `teeth_whiten` → `amount`, `lips_color` → tiêu đề nhóm, `lips_gloss` → `gloss`. Tooltip mắt đỏ chỉ nói về mạch lòng trắng. Tooltip sáng mắt mô tả mức mặc định 10/20/30 và giữ catchlight.
- T-R04-08 thêm control `retouch.face.lips_saturation` và `retouch.face.lips_hue`, mỗi key có `label`, `tooltip_short`, `tooltip_long`, `guide_anchor`. Dùng thuật ngữ theo catalog §11 và sinh lại help/i18n.
- Thông báo info cục bộ dùng `retouch.face.info_teeth_not_visible`, `retouch.face.info_low_confidence`, `retouch.face.info_face_profile`, `retouch.face.info_face_too_small` (chuỗi trạng thái vi/en do T-R04-08 bổ sung). Lỗi dùng `common.error.*` sẵn có. Cảnh báo G-12 dùng key của R06.
- **Sổ hướng dẫn:** `07-tao-dang-khuon-mat-va-co-the#mat-rang-moi` (giải thích trần tự nhiên, ví dụ "mắt đèn pin", "răng sứ" bằng ảnh tổng hợp).
### 6.3 Rào chắn thẩm mỹ & A11y
- Trần cứng nằm trong thuật toán (không mở khóa); trần tự động theo level do R06 áp cho nguồn tự động, luôn có thông báo + "Áp đủ mức" (SPEC-R06).
- Không đổi màu mống mắt; không thêm catchlight; môi không bao giờ tự động.
- A11y: slider bước bàn phím (←/→ 1, Shift 10), aria-valuetext đọc giá trị theo locale.

## 7. Dữ liệu & hợp đồng
- `contracts/feature-color-math.md` — công thức đầy đủ, thống kê, soft-clip, gamut mapping, bảng trần §5, `FeatureMetrics` (định nghĩa trường), dữ liệu tổng hợp SYN-EYE/TEETH/LIP.
- `contracts/feature_types.rs` — `EyeEnhanceParams`, `TeethWhitenParams`, `LipColorParams`, `FeatureMetrics`, `CapHit`, `level_defaults`, trait `FeatureRetoucher`, struct GPU `FeatureUniforms`.
- `contracts/eye_mouth.schema.json` — schema lớp `eye_enhance`, `teeth_whiten`, `lip_color` (oneOf theo `type`). Phong bì P02 `params/2.json#/properties/retouch` (tối đa 64 lớp), N15. JSON Pointer ghi History/Patch là `/retouch/layers/…`. P13 lưu `retouch` ở gốc sidecar v3 và tại `snapshots[].state.retouch`, dùng lại `FaceRef` của P13 (DEC-151).
- IPC mở rộng các lệnh `ret_apply_auto`, `ret_layer_upsert`, `ret_layer_delete`, `ret_get_metrics` do R01 định nghĩa. Hợp đồng R04 tại `feature-color-math.md` §7.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M04 (`sclera_*`, `iris_*`, `eye_*`, `teeth`, `mouth_inner`, `lip_*`, `low_confidence`; IoU ship floor iris ≥ 0,75, teeth ≥ 0,70), M03 (IOD, tâm/bán kính mống mắt, cờ chất lượng và id mặt), R01 (`skin-common.md`), P02 (N15, A04 qua CHG-001), P04 (Oklab, Lab D50, ΔE00), P11 (tile/halo), P13 (sidecar `retouch.layers`, CHG-002 `face_ref`), F05 (i18n), R06 (`limit` và G-12), executor phát triển dùng chung (CHG-0085).
- **Rủi ro:** (1) mask `teeth` heuristic (IoU floor 0,70) → làm trắng lan lợi/môi: chặn bằng trọng số a* tương đối + erode; (2) mask lòng trắng nhỏ ở mắt híp/nheo cười → hiệu lực thấp, chấp nhận; (3) ánh sáng màu (neon) — trần tuyệt đối L* 92 vẫn đúng, nhưng sàn chroma tương đối giữ cast có chủ đích; (4) kính mắt phản chiếu bị coi là catchlight → không đổi (an toàn); (5) mặc định level cần chứng cứ BAP; (6) quan hệ "răng không sáng hơn lòng trắng" được báo cáo bằng số đo tham khảo (Q5).

## 9. Câu hỏi mở (đã chốt qua CHG-0086)
- [x] Q1 — Dùng trần cứng P95 L* răng ≤ 92 theo BR-013/DEC-079. L* trung bình sau > 90 là ngưỡng cảnh báo vàng của R06 theo FR-100 và giữ nguyên chỉnh sửa.
- [x] Q2 — R04 cung cấp số đo cho G-12 mức vàng của R06 trong v1. Gate G0 Q-13 đã chốt điều kiện DEC-084, và REQ-R06-14 sở hữu luật.
- [x] Q3 — Giữ bảng mặc định và trần §6.1 làm nguồn cho R04 và R06; Context Profile chỉ chọn level. BAP kiểm chứng trước bật mặc định phát hành; hoãn đồng bộ bảng Concept để tránh hai nguồn chuẩn.
- [x] Q4 — Màu môi chỉnh tay theo mặt với `saturation`, `hue` riêng và `gloss` riêng theo FR-101. Giữ `lips_color` làm nhãn nhóm; thêm hai key control vi/en trong T-R04-08. Concept §6 đưa mắt/răng/môi vào v1.
- [x] Q5 — Giữ `teeth_vs_sclera_dl` làm số đo tham khảo, trả null nếu thiếu vùng. So sánh độ sáng liên vùng nhạy với chiếu sáng; G-12 dùng các phép đo đã chốt của R06.
- [x] Q6 — Hoãn khử đỏ đồng tử do flash sau v1. FR-098 chỉ xử lý mạch đỏ lòng trắng.
- [x] Q7 — Gate yêu cầu ≥ 30 số đo hợp lệ cho mỗi nhóm Monk, cho từng chỉ số tương ứng. Thiếu ảnh có release hoặc thiếu mắt/răng thấy rõ thì ghi “không đủ dữ liệu” và gate chưa đạt (BLK-002, DEC-031/072).
- [x] Q8 — Chốt các ngưỡng §5 làm điều kiện bật phát hành, đo qua T-R04-02 và TC-PERF-FEAT-001. Nếu Hessian không đạt thì thử cổng độ đỏ `V = 1` đã nêu trong plan; chỉ dùng khi đạt cả chất lượng, Monk và hiệu năng. Nếu cả hai đường trượt, giữ cờ phát hành tắt và ghi kết quả.
