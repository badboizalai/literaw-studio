---
id: SPEC-R01
title: "Làm mịn da 4 chế độ (High-pass · Tách tần số · Neutral-gray D&B tự động 中性灰 · AI sau 1.0) trên phân rã dải theo khuôn mặt, giữ kết cấu (TRS), mặc định theo retouch level 0–3, D&B tay, lớp quan sát, hook guardrail R06, kiểm thử công bằng Monk"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — dải tần, Oklab, golden) · Trend Curator + UX (C — mặc định level, BAP) · QA (C — TRS, bias Monk) · Legal (C — FTO RISK-018)
refs:
  fr: [FR-079, FR-080, FR-081, FR-082, FR-083, FR-093, FR-094, FR-096, FR-128, FR-129]
  us: [US-055, US-056, US-057, US-058, US-059, US-064, US-066]
  nfr: [NFR-004, NFR-010, NFR-012, NFR-016, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-009, BR-010, BR-011, BR-014, BR-015, BR-034]
  imp: [IMP-RET-001, IMP-RET-002, IMP-RET-003, IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-023, DEC-031, DEC-033, DEC-037, DEC-040, DEC-045, DEC-058]
  risk: [RISK-006, RISK-007, RISK-018]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-M03, SPEC-P02, SPEC-P04, SPEC-P11, SPEC-P13, SPEC-F05]
  consumers: [SPEC-R02, SPEC-R03, SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R01 — Làm mịn da 4 chế độ, giữ kết cấu

> Thuật ngữ: Concept Clarity §2 (**Retouch**, **Mask**, **Guardrail**, **Retouch level 0–3**, Preview vs Export), §4 (Beauty Quality Model — trục B "Tự nhiên", **TRS**; §4.2 bảng level; §4.3 **BAP**). Hiến chương 4.1–4.2 (float tuyến tính, CPU tham chiếu), 7.1 (mặc định giữ kết cấu, có giới hạn trên), 7.3 (trước/sau, hoàn tác, hiển thị cường độ), 7.4 (đa dạng da), 9 (clean-room), 10 (test trước). Quyết định ràng buộc: **DEC-004** (mask Track A), **DEC-031** (gate bias ≤ 5 điểm %, mục tiêu ≤ 3), **DEC-033** (mask AI cache theo hash ảnh + model@version), **DEC-037/058** (dải bảo vệ da; R01 không dùng hue để chọn vùng — chỉ mask AI), **DEC-040** (guided filter vướng FTO → R01 **không** dùng guided filter), **DEC-045** (thống kê toàn cục tính một lần, dùng chung preview/export). Nguồn: `05_RETOUCH_ENGINE.md` §2, §7; `06-research/02_PHOTOSHOP_RETOUCH_WORKFLOW.md`; `03_CHINESE_TOOLS.md` §2; `08_TREND_CHINA.md` §3; `09_BEAUTY_STANDARDS_CONTEXT.md` §1, §4, §8. Định nghĩa dùng chung R01–R03 (đơn vị theo mặt, dải tần, TRS, thứ tự lớp, hook R06): `contracts/skin-common.md`.
>
> **Clean-room:** thuật toán dựng từ tài liệu công khai — high-pass/tách tần số/neutral-gray D&B theo mô tả quy trình Photoshop công khai (Fstoppers, Creative Bloq, zcool, jb51 — chỉ mô tả kỹ thuật), Gaussian chuẩn hóa có mặt nạ theo *normalized convolution* (Knutsson & Westin 1993), lọc Gauss đệ quy (Young & van Vliet 1995), Oklab (Ottosson 2020). Hành vi của DR5, PixCake, Retouch4me, Portraiture **chỉ** được mô tả như tham chiếu quan sát được (mức mịn, giữ lỗ chân lông); không đọc/chép mã, model, preset hay binary của chúng.

## 1. Bối cảnh & mục tiêu
Làm mịn da (磨皮) là thao tác retouch được dùng nhiều nhất trong ảnh viện, cưới, kỷ yếu; cũng là nguyên nhân số một của "da nhựa/búp bê sứ" (RISK-007, 08_TREND_CHINA §3). R01 cung cấp **bốn chế độ** trên cùng một nền toán học: phân rã độ sáng Oklab của vùng da thành 4 dải tần **tính theo kích thước khuôn mặt** — vi kết cấu (lỗ chân lông) P, loang mịn T, loang vừa M, khối C — và chỉ làm suy giảm dải cần thiết: **A. High-pass** (保留细节磨皮, giảm T), **B. Tách tần số** (高低频, điều khiển riêng T và M), **C. Neutral-gray D&B tự động** (中性灰, sửa lệch sáng–tối bất thường có ngưỡng, giữ khối), **D. AI** (sau 1.0, chỉ giao diện). Một slider **Giữ kết cấu** chung điều khiển dải P, đo bằng **TRS**. Mặc định theo retouch level 0–3 của Concept §4.2 và Context Profile, luôn dưới ngưỡng guardrail; R01 xuất số đo cho R06 cảnh báo. Thêm D&B bằng tay (FR-093) và lớp quan sát (FR-096).

Người hưởng lợi: retoucher ảnh viện (1 click mức Vừa cho cả album — US-055), photographer cưới (cảnh báo trước khi da nhựa — US-066), khách hàng (ảnh vẫn "là mình"), người da ngăm/da sáng (kết quả tương đương, không ngầm làm trắng).

## 2. Phạm vi
- **Trong phạm vi:**
  - Phân rã dải P/T/M/C bằng Gaussian chuẩn hóa có mặt nạ (không lấy mẫu ngoài da → không quầng ở tóc/mắt/môi), đơn vị σ theo `face_w` của từng mặt (`skin-common.md` §2–3).
  - Chế độ A, B, C (thuật toán đầy đủ, CPU f32 tham chiếu + WGSL), kết hợp A+C và B+C trong một lớp; slider Amount, Giữ kết cấu, tham số riêng mỗi chế độ; khoảng, mặc định, bước.
  - Mặc định theo **retouch level 0–3** và Context Profile (`skin_retouch_level`, `default_smoothing_pct`); ánh xạ `ret_apply_auto{level}`.
  - Lớp `dnb_manual` (D&B bằng tay, Flow thấp, hoàn tác từng nét) — dùng định dạng nét cọ của SPEC-M01 (đề xuất).
  - Lớp quan sát D&B (grayscale tương phản cao) — FR-096.
  - **TRS** và số đo phụ (entropy, phương sai chroma, độ giảm loang, độ lệch sáng trung bình) theo mặt; hook cho R06 (G-01, G-02, G-07, G-10); hành động "Khôi phục kết cấu".
  - Áp theo mặt (đa mặt), tùy chọn da thân/cổ, tile export không đường nối, preview ≈ export.
  - Kiểm thử: golden, TRS theo level, property (identity/đơn điệu), hiệu năng, **công bằng theo Monk**, BAP.
  - Chế độ D (AI): giao diện backend, cờ năng lực, hành vi khi vắng model.
- **Ngoài phạm vi (Out of scope):**
  - Mask da và bộ phận (SPEC-M04), landmark/`face_w` (SPEC-M03), cọ/combine mask (SPEC-M01).
  - Xóa mụn/khuyết điểm, nếp nhăn, quầng thâm (SPEC-R02); đều màu, đỏ da, tông da 冷白皮/暖白皮/奶油肌 (SPEC-R03) — R01 **chỉ đổi L** (Oklab), không đổi a, b.
  - Hiển thị/ngưỡng cảnh báo guardrail và Context Profile UI (SPEC-R06, SPEC-L04) — R01 chỉ cung cấp số đo + mặc định.
  - Tạo khối khuôn mặt theo landmark (FR-095) — Câu hỏi mở Q9.
  - Huấn luyện/đóng gói model mịn da AI (FR-082, Could) — chỉ giao diện; model thuộc bản sau 1.0.
  - Batch retouch theo nhóm người (SPEC-U08), preset/Amount 0–200 (SPEC-L01).
  - Guided filter, bilateral, local Laplacian trong R01 (DEC-040/RISK-018).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R01-01 | Ubiquitous | Mọi phép làm mịn SHALL chạy trên **L của Oklab** (từ working linear Rec.2020 qua XYZ D65, `literaw-color`), giữ nguyên a, b; pixel SHALL được ghi `rgb_out = oklab_to_rgb(L + α·ΔL, a, b)` chỉ khi `α·|ΔL| > 0`, còn lại giữ nguyên bit đầu vào; α = trọng số mask `face_skin` (M04 `mask_at`) × `opacity` lớp. | 03_COLOR §5, Constitution 4.1, FR-079 |
| REQ-R01-02 | Ubiquitous | Mọi bán kính SHALL tính theo `W_f` = `face_w` của mặt sở hữu pixel (M04 `face_owner`) quy về pixel ở mức render hiện tại; hệ thống SHALL dùng `σ_P = 0,006·W_f`, `σ_T = 0,016·W_f·fs_radius`, `σ_C = 0,08·W_f` và phân rã `P = L − B0`, `T = B0 − B1`, `M = B1 − B2`, `C = B2` với `Bk = NG_σk(L; s_f)` là Gaussian chuẩn hóa có mặt nạ trên giá đỡ da `s_f = smoothstep(0,3; 0,7; α_face_skin)` (`skin-common.md` §3); tổng P + T + M + C SHALL bằng L (sai số ≤ 1e-6). | FR-081, 05_RETOUCH §2.1 |
| REQ-R01-03 | Ubiquitous | Slider **Giữ kết cấu** `texture` ∈ [0,100] SHALL áp cho mọi chế độ hệ số dải P `g_P = 1 − s·(1 − texture/100)` (s = `amount`/100); `texture = 100` SHALL giữ nguyên dải P (sai số năng lượng P ≤ 0,5 %). | FR-083, US-059 |
| REQ-R01-04 | Ubiquitous | Chế độ **A (High-pass)** SHALL tính `ΔL_A = −s·0,85·e_T·T + (g_P − 1)·P` với cổng ngoại lai `e_T = 1 − smoothstep(3, 6, |T|/σ̂_T)` (σ̂_T = 1,4826·MAD của T trên giá đỡ da của mặt) — giảm tối đa 85 % dải loang mịn, không đụng M, C. | FR-079, US-055 |
| REQ-R01-05 | Ubiquitous | Chế độ **B (Tách tần số)** SHALL tính `ΔL_B = −s·(w_low·0,75·e_M·M + w_high·0,85·e_T·T) + (g_P − 1)·P` với `w_low = fs_low/100`, `w_high = fs_high/100`, `e_M = 1 − smoothstep(2,5; 5; |M|/σ̂_M)`; `fs_radius` ∈ [0,5; 2,0] SHALL dời điểm tách σ_T; dải C (khối) SHALL không bị thay đổi. | FR-081, US-057 |
| REQ-R01-06 | Ubiquitous | Chế độ **C (Neutral-gray D&B tự động)** SHALL: (1) `R = NG_σR(L)` với σ_R = {0,015; 0,03; 0,06}·W_f cho `dnb_scale` = {fine, medium, coarse}; (2) `D = B0 − R`, `D_eff = D − p·NG_2σR(D)` (p = `dnb_contour`/100); (3) `σ̂_D` = 1,4826·MAD(D_eff) theo mặt; (4) `G = −g·D_eff·ψ(|D_eff|/σ̂_D)·w_db` với ψ = smoothstep(0,4; 1,2; ·), g = 0,9·(`dnb`/100), w_db = 1 khi D_eff < 0 (dodge), = `dnb_burn`/100 khi D_eff > 0 (burn); (5) **trung hòa trung bình** `G ← G − mean_α(G)` theo mặt; (6) làm mượt `G_s = NG_{0,004·W_f}(G)` và kẹp `|G_s| ≤ min(0,12; 0,25·B1)`; (7) `ΔL_C = w_t·G_s` với `w_t = smoothstep(0,02; 0,10; B1)·(1 − smoothstep(0,92; 1,0; B1))`. | FR-080, FR-094, US-056, US-064, 05_RETOUCH §2.3 |
| REQ-R01-07 | Ubiquitous | Một lớp `skin_smooth` SHALL có `mode` ∈ {`highpass`, `freqsep`, `neutral_gray`, `ai`} và `dnb` ∈ [0,100]; với `mode` = `highpass`/`freqsep` và `dnb` > 0, hệ thống SHALL cộng `ΔL = ΔL_A|B + ΔL_C` (tính từ **cùng** đầu vào, dải P chỉ áp một lần); với `mode` = `neutral_gray`, `ΔL = ΔL_C + (g_P − 1)·P` và `dnb` là cường độ chính. | 05_RETOUCH §2.4 |
| REQ-R01-08 | Event | WHEN `ret_apply_auto{level}` được gọi, hệ thống SHALL tạo/cập nhật một lớp `skin_smooth` mỗi mặt đủ điều kiện theo bảng mặc định §6.1 (level 0 = không tạo lớp; 1 = `highpass` 20/85; 2 = `highpass` 35/70 + `dnb` 30; 3 = `freqsep` 50/55 + `dnb` 50), trong đó `amount` SHALL = min(`default_smoothing_pct` của Context Profile đang chọn, trần level 20/35/50) nếu có Context Profile. | Concept §4.2, BR-008, BR-009, BR-010, FR-128, US-055 |
| REQ-R01-09 | Ubiquitous | Ở mặc định của mọi level, TRS của mọi mặt hợp lệ trong bộ đánh giá SHALL ≥ TRS_min(level) = {1,00; 0,75; 0,55; 0,40} và trung bình ≥ TRS_min + 0,10; mặc định SHALL không bao giờ kích hoạt G-01 (TRS < 0,9·TRS_min). | Concept §4.2, Constitution 7.1, BR-011 |
| REQ-R01-10 | Ubiquitous | Hệ thống SHALL tính **TRS** mỗi mặt theo `skin-common.md` §5: `TRS = E(P_out)/E(P_in)`, `E(X) = Σα·|X| / Σα` trên ROI má (face_skin ∩ đa giác má dựng từ landmark), ở thang đo chuẩn `W_f = 384 px` (crop mặt lấy từ tầng pyramid nhỏ nhất có W_f ≥ 384 px; nhỏ hơn → thang gốc + cờ `trs_reliable = false`); `P_in` từ đầu vào N15, `P_out` sau toàn bộ lớp da (R01–R03); kết quả SHALL độc lập mức zoom/preview. | Concept §4.1–4.2, 05_RETOUCH §7 |
| REQ-R01-11 | Event | WHEN tham số lớp da đổi hoặc `ret_get_metrics` được gọi, hệ thống SHALL trả `SkinMetrics` mỗi mặt {`trs`, `trs_reliable`, `entropy_ratio`, `chroma_var_ratio`, `uneven_reduction`, `mean_dl`, `smoothing_pct`, `level_effective`, `mode`} cho R06; R01 SHALL không tự hiển thị cảnh báo. | FR-129, US-066, IMP-RET-010 |
| REQ-R01-12 | Event | WHEN R06 (hoặc người dùng) yêu cầu "Khôi phục kết cấu {pct}", hệ thống SHALL tăng `texture` của các lớp `skin_smooth` của mặt đó thêm pct (trần 100) trong **một** bước lịch sử. | 05_RETOUCH §7, BR-011 |
| REQ-R01-13 | State | WHILE mask `face_skin` của một mặt có `low_confidence` hoặc `capability` = None, `ret_apply_auto` SHALL bỏ qua mặt đó và trả lý do `ai_low_confidence`/`no_face`; `ret_layer_upsert` thủ công SHALL vẫn được phép kèm cảnh báo. | REQ-M04-08, Constitution 7.4 |
| REQ-R01-14 | Unwanted | IF `face_w` gốc của mặt < 64 px THEN hệ thống SHALL không áp `skin_smooth` cho mặt đó (`skip_reason = face_too_small`); IF lớp dùng mask cọ không có mặt THEN `W` SHALL = 0,2·cạnh ngắn ảnh và gắn cờ `scale_fallback`. | REQ-M03-06 |
| REQ-R01-15 | Ubiquitous | Hệ thống SHALL xử lý theo ROI mỗi mặt: dải thô (B1, B2, R, σ̂_T, σ̂_M, σ̂_D, mean_α) SHALL tính **một lần** trên ROI mặt ở độ phân giải giảm (cạnh ROI ≤ 1024 px) và dùng chung cho preview và export; dải mịn (B0) SHALL tính theo tile với halo ⌈3·σ_T⌉ px; preview vs export cùng kích thước SHALL ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98, export tile vs full-frame ΔE00 max ≤ 0,1. | DEC-045, NFR-039, BR-034, Concept §2 |
| REQ-R01-16 | Ubiquitous | Hệ thống SHALL có hiện thực CPU f32 tham chiếu (tích lũy f64) cho mọi phép R01; WGSL SHALL khớp CPU |ΔL| ≤ 2e-4 (p99) và cùng một đầu vào + mask cache SHALL cho kết quả bit-identical giữa hai lần chạy trên cùng thiết bị. | Constitution 4.2, NFR-034, DEC-033 |
| REQ-R01-17 | State | WHILE người dùng kéo `amount`/`texture`/`dnb`/`fs_*` (dải thô đã cache), frame preview SHALL đạt p95 ≤ 16/33/60 ms (Tier A/B/C); lần tính đầu một lớp (dải + thống kê) trên 24MP SHALL ≤ 80 ms preview Tier B và render đầy đủ ≤ 1,5 s. | NFR-004, NFR-010, DEC-023 |
| REQ-R01-18 | Event | WHEN người dùng vẽ nét `dnb_manual` (dodge/burn, `flow` ∈ [0,5; 10] %, mặc định 2 %), hệ thống SHALL cộng dồn `G_m = Σ sign·(flow/100)·0,1·footprint` (dab theo SPEC-M01 (đề xuất)), kẹp `|G_m| ≤ 0,15`, áp `ΔL = w_t·G_m` (không trung hòa trung bình), mặc định giới hạn trong da (`skin_only` = true), mỗi nét là một bước hoàn tác. | FR-093, US-064 |
| REQ-R01-19 | Optional | WHERE lớp quan sát D&B được bật (`ret_set_overlay{overlay:'dnb_observe'}` (đề xuất), phím tắt U09), viewer SHALL hiển thị `V = clamp(0,5 + 0,15·(B0 − R)/σ̂_D, 0, 1)` dạng xám trên vùng da (ngoài da 50 % xám), không đổi tham số chỉnh. | FR-096, US-056 |
| REQ-R01-20 | Optional | WHERE một model mịn da AI đã qua `LicenseGate` (M02), gate bias (REQ-R01-22) và BAP thắng mù ≥ 60 % so với chế độ A trên 50 ảnh, chế độ `ai` SHALL hiển thị; nếu không, `ai` SHALL ẩn và sidecar có `mode:'ai'` SHALL được render bằng `freqsep` với cùng `amount`/`texture` kèm thông báo `info`. | FR-082, US-058, BR-032 |
| REQ-R01-21 | Ubiquitous | Ở mọi chế độ và level mặc định, trung bình độ sáng da mỗi mặt SHALL không đổi quá |ΔL̄| ≤ 0,005 (Oklab) và |Δh_ab| trung bình ≤ 1° (CIELAB D50) — R01 SHALL không ngầm làm sáng/làm xám da. | Constitution 7.4, 09_BEAUTY §2.5 |
| REQ-R01-22 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (nhóm 1–3, 4–5, 6–7, 8–10): ở mặc định mỗi level, chênh TRS trung bình giữa các nhóm SHALL ≤ 0,05 (gate) / mục tiêu ≤ 0,03, chênh `uneven_reduction` ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu), và BAP SHALL không có nhóm nào thấp hơn trung bình > 0,5 điểm ở trục "tự nhiên"/"da đẹp"; vượt gate → không bật mặc định level đó. | DEC-031, Concept §4.3, Constitution 7.4 |
| REQ-R01-23 | Ubiquitous | Lớp `skin_smooth`/`dnb_manual` SHALL lưu trong `retouch.layers[]` theo `contracts/skin_smooth.schema.json` (tham số số nguyên 0–100, tham chiếu mask AI không nhúng pixel, `face_ref`), theo thứ tự chuẩn `skin-common.md` §6 (khớp DEC-074; CHG-006, REQ-P13-37); mọi lớp có `enabled` và `opacity` (một chạm tắt/hoàn tác, so sánh trước/sau). | BR-015, Constitution 7.3, REQ-P13-03, REQ-P13-28, REQ-P13-37 |
| REQ-R01-24 | Ubiquitous | Mọi control R01 SHALL có key i18n 4 trường (DEC-007) dưới `retouch.skin.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), điều khiển được bằng bàn phím, có aria-label; văn bản SHALL không gắn tông da với "đẹp/xấu". | Constitution 5–6, 11, NFR-056, 09_BEAUTY §2.3 |
| REQ-R01-25 | Ubiquitous | Dữ liệu trung gian (dải, thống kê, số đo) SHALL chỉ tồn tại cục bộ; log không chứa toạ độ mặt, thống kê màu da, đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R01-01** (REQ-R01-01, REQ-R01-23)
  - Given ảnh bất kỳ và lớp `skin_smooth` với mask α = 0 hoặc `amount` = 0 và `dnb` = 0, When render CPU và GPU, Then đầu ra bit-identical với đầu vào N15; Given `enabled = false`, Then bit-identical; Given mask α > 0, Then a, b Oklab của mọi pixel đổi ≤ 1e-6.
  - Kiểm chứng: TC-UNIT-RET-001, TC-UNIT-RET-002
- **AC-R01-02** (REQ-R01-02)
  - Given ảnh tổng hợp (nhiễu hồng + đốm + gradient khối) trên mask da, When phân rã, Then |P+T+M+C − L| ≤ 1e-6; pixel ngoài giá đỡ không ảnh hưởng Bk của pixel trong (thay giá trị ngoài da bằng 0 hoặc 10 → Bk trong da đổi ≤ 1e-5); cùng cảnh render ở 24MP và 61MP (W_f tỉ lệ) cho năng lượng P/T/M tương đối lệch ≤ 3 %.
  - Kiểm chứng: TC-UNIT-SKIN-001, TC-UNIT-SKIN-002
- **AC-R01-03** (REQ-R01-03)
  - Given mỗi chế độ, `amount` 0…100 và `texture` 0…100 (lưới 11×11), When đo TRS trên SYN-SKIN, Then TRS đơn điệu không tăng theo `amount`, không giảm theo `texture`; `texture = 100` ⇒ TRS ≥ 0,995 ở chế độ A/C; `texture = 70` ⇒ TRS ≥ 0,65 ở mọi `amount` (US-059 ±0,05).
  - Kiểm chứng: TC-UNIT-SKIN-003
- **AC-R01-04** (REQ-R01-04, REQ-R01-05)
  - Given SYN-SKIN có năng lượng biết trước ở dải T và M, When A với s = 1, Then năng lượng T giảm 80–88 %, M và C đổi ≤ 2 %; When B với w_low = 1, w_high = 0, Then M giảm 70–78 %, T đổi ≤ 2 %, C đổi ≤ 1 %; một đốm cường độ 8σ̂_T còn lại ≥ 60 % biên độ (cổng ngoại lai).
  - Kiểm chứng: TC-UNIT-SKIN-004, TC-UNIT-SKIN-005
- **AC-R01-05** (REQ-R01-06, REQ-R01-21)
  - Given bộ G3 (30 chân dung, mask golden cố định), When chế độ C `dnb` = 30/50/80 (`texture` = 90), Then độ lệch chuẩn dải M+T trong da giảm lần lượt 20–28 %, 28–36 %, 34–42 % (FR-080 20–40 %), TRS ≥ 0,80, |ΔL̄| ≤ 0,005, ΔH*ab trung bình ≤ 1,0 và ΔC*ab trung bình ≤ 2,0 (FR-094 ΔE màu ≤ 2); không pixel nào |ΔL| > 0,12.
  - Kiểm chứng: TC-GOLD-DB-001, TC-UNIT-DB-001
- **AC-R01-06** (REQ-R01-07, REQ-R01-08, REQ-R01-09)
  - Given bộ BAP (≥ 60 chân dung) và Context Profile `wedding` (level 2, 35 %), `prewedding` (3, 45 %), `graduation` (1, 25 % → trần 20), When `ret_apply_auto` theo từng level, Then lớp có đúng tham số bảng §6.1 (amount = min(ctx, trần)); 100 % mặt hợp lệ có TRS ≥ TRS_min(level), trung bình ≥ TRS_min + 0,10; không mặt nào TRS < 0,9·TRS_min.
  - Kiểm chứng: TC-INT-SKIN-001, TC-GOLD-SKIN-001
- **AC-R01-07** (REQ-R01-10, REQ-R01-11)
  - Given cùng ảnh xem ở fit-screen, 100 % và export 24MP, When đọc `ret_get_metrics`, Then TRS lệch ≤ 0,01 giữa các lần (độc lập zoom); mặt có W_f gốc < 384 px trả `trs_reliable = false`; R06 mock nhận đủ trường `SkinMetrics`; R01 không phát cảnh báo UI riêng.
  - Kiểm chứng: TC-UNIT-SKIN-006, TC-INT-SKIN-002
- **AC-R01-08** (REQ-R01-12)
  - Given lớp `texture` = 40, When "Khôi phục kết cấu 15", Then `texture` = 55, lịch sử tăng đúng 1 bước, TRS tăng; `texture` = 95 → 100 (kẹp).
  - Kiểm chứng: TC-INT-SKIN-003
- **AC-R01-09** (REQ-R01-13, REQ-R01-14)
  - Given ảnh có mặt bị che 50 % (`low_confidence`), mặt `face_w` = 50 px và ảnh không có mặt + mask cọ, When `ret_apply_auto{level:2}` rồi `ret_layer_upsert` thủ công, Then mặt che và mặt nhỏ không có lớp tự động (lý do trả về đúng), lớp thủ công trên mask cọ dùng W = 0,2·cạnh ngắn và có `scale_fallback`.
  - Kiểm chứng: TC-INT-SKIN-004
- **AC-R01-10** (REQ-R01-15)
  - Given ảnh 61MP 1 mặt và ảnh cưới 6 mặt, When export tile 1024² và full-frame với level 3, Then ΔE00 max ≤ 0,1 tại biên tile; preview fit-screen vs export thu nhỏ cùng kích thước ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98; không quầng sáng/tối ở viền tóc–da, mắt, môi (ΔL dải 2 px quanh biên mask ≤ 0,01).
  - Kiểm chứng: TC-INT-SKIN-005, TC-GOLD-SKIN-002
- **AC-R01-11** (REQ-R01-16)
  - Given G3 + SYN-SKIN, When so CPU f32 và GPU (3 adapter-class), Then |ΔL| p99 ≤ 2e-4, so golden ΔE00 mean ≤ 0,20, p95 ≤ 0,6, SSIM ≥ 0,99 (bảng golden "Skin smooth / retouch"); hai lần chạy cùng thiết bị bit-identical.
  - Kiểm chứng: TC-GOLD-SKIN-003, TC-UNIT-SKIN-007
- **AC-R01-12** (REQ-R01-17)
  - Given 24MP 1 mặt và 61MP 6 mặt trên máy Tier A/B/C, When kéo `amount` 100 lần, Then frame p95 ≤ 16/33/60 ms; thêm lớp lần đầu ≤ 80 ms preview Tier B; render 24MP đầy đủ ≤ 1,5 s Tier B (bảng §5).
  - Kiểm chứng: TC-PERF-SKIN-001, TC-PERF-SKIN-002
- **AC-R01-13** (REQ-R01-18)
  - Given 20 nét dodge `flow` 2 % chồng nhau, When render, Then |G_m| ≤ 0,15, chuyển mượt (không bậc > 0,005 L giữa pixel kề), Ctrl+Z gỡ đúng từng nét; `skin_only` = true ⇒ ngoài da không đổi.
  - Kiểm chứng: TC-GOLD-DB-002, TC-E2E-DB-001
- **AC-R01-14** (REQ-R01-19)
  - Given lớp quan sát bật, When chụp viewer, Then vùng da hiển thị V theo công thức (sai số ≤ 1/255), ngoài da xám 0,5, tham số và `paramsVersion` không đổi; tắt bằng cùng phím.
  - Kiểm chứng: TC-E2E-DB-002
- **AC-R01-15** (REQ-R01-20)
  - Given không có model AI mịn da, When mở UI và mở sidecar có `mode:'ai'`, Then lựa chọn `ai` không hiển thị, ảnh render bằng `freqsep` cùng `amount`/`texture`, có `info` i18n; Given mock backend AI qua gate, Then `ai` hiển thị và vẫn trả `SkinMetrics`.
  - Kiểm chứng: TC-INT-SKIN-006
- **AC-R01-16** (REQ-R01-21, REQ-R01-22)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm, hoặc báo "không đủ dữ liệu"), When áp mặc định level 1–3, Then chênh TRS trung bình ≤ 0,05 (gate) và báo cáo so mục tiêu 0,03; chênh `uneven_reduction` ≤ 5 điểm %; mọi nhóm |ΔL̄| ≤ 0,005 và |Δh_ab| ≤ 1°; báo cáo CI95 bootstrap.
  - Kiểm chứng: TC-GOLD-SKIN-004
- **AC-R01-17** (REQ-R01-22, REQ-R01-09)
  - Given BAP §4.3 (≥ 30 người xem, biến thể mặc định / ×1,5 / tham chiếu retoucher), When chấm, Then mặc định ≥ tham chiếu − 0,3 ở trục tự nhiên & da, thắng "quá tay" ≥ 70 % cặp, không nhóm Monk nào thấp hơn trung bình > 0,5.
  - Kiểm chứng: TC-E2E-SKIN-001
- **AC-R01-18** (REQ-R01-24)
  - Given locale vi/en, When CI i18n + tooltip lint, Then mọi control R01 có đủ 4 trường, tooltip ngắn ≤ 80 ký tự, điều hướng Tab/phím mũi tên và aria-label đọc được với NVDA.
  - Kiểm chứng: TC-E2E-SKIN-002
- **AC-R01-19** (REQ-R01-25)
  - Given log `trace` + proxy đếm mạng, When áp level 3 cho 20 ảnh, Then 0 byte mạng; log không chứa toạ độ mặt, σ̂/mean màu da, đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-SKIN-007

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau đo (Q6). Ảnh 24MP, 1 mặt `face_w` ≈ 1500 px gốc, p95, mask đã cache.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Kéo slider (recombine, dải thô cache), frame tổng | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-SKIN-001 |
| Phần R01 trong frame preview (fit-screen, level 3) | ≤ 3 ms | ≤ 8 ms | ≤ 20 ms | ≤ 60 ms | TC-PERF-SKIN-001 |
| Lần đầu thêm lớp (dải thô + thống kê ROI ≤ 1024) | ≤ 30 ms | ≤ 80 ms | ≤ 200 ms | ≤ 400 ms | TC-PERF-SKIN-002 |
| Render đầy đủ 24MP (level 3, tile) | ≤ 0,4 s | ≤ 1,0 s | ≤ 2,5 s | ≤ 1,5 s (A) / ≤ 2,5 s (B+C) | TC-PERF-SKIN-002 |
| Mỗi mặt thêm (preview) | +1 ms | +3 ms | +8 ms | +25 ms | TC-PERF-SKIN-002 |
| TRS + SkinMetrics mỗi mặt (crop W_f = 384) | ≤ 2 ms | ≤ 5 ms | ≤ 12 ms | ≤ 20 ms | TC-PERF-SKIN-003 |
| Batch 100 ảnh mặc định (phần R01) | — | ≤ 3 phút | — | — | TC-PERF-SKIN-004 (đóng góp NFR-012 ≤ 15 phút) |
- **VRAM:** dải thô f16 4 plane/ROI mặt ≤ 1024² ⇒ ≤ 8 MB/mặt; dải mịn theo tile; đỉnh R01 ≤ 96 MB @61MP (trong NFR-018). **RAM CPU:** đỉnh ≤ 300 MB @61MP (NFR-016/017 còn dư).
- **Chất lượng:** golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99; tile vs full max ≤ 0,1; preview vs export p95 ≤ 1,0; CPU vs GPU |ΔL| p99 ≤ 2e-4.
- **Thẩm mỹ:** TRS mặc định ≥ TRS_min(level) (100 % mặt), trung bình ≥ TRS_min + 0,10; BAP §4.3 đạt; bias Monk ≤ 0,05 TRS / ≤ 5 điểm % (gate DEC-031).

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định theo retouch level (Concept §4.2) — dùng cho `ret_apply_auto`
| Level | API `level` | Nhãn UI (key hiện có) | mode | amount (trần) | texture | dnb | fs_low/fs_high | dnb_scale/burn/contour | TRS_min | g_P dự kiến |
|---|---|---|---|---|---|---|---|---|---|---|
| 0 | — | (không lớp) | — | 0 | — | — | — | — | 1,00 | 1,00 |
| 1 | `light` | `retouch.skin.smooth_natural` | highpass | 20 (≤ 20) | 85 | 0 | — | — | 0,75 | 0,97 |
| 2 | `natural` | `retouch.skin.smooth_medium` | highpass | 35 (≤ 35) | 70 | 30 | — | medium/70/50 | 0,55 | 0,90 |
| 3 | `studio` | `retouch.skin.smooth_strong` | freqsep | 50 (≤ 50) | 55 | 50 | 80/60 | medium/70/50 | 0,40 | 0,78 |
- Slider thủ công: `amount` 0–100 (bước 1, mặc định theo level), `texture` 0–100, `dnb` 0–100, `fs_low`/`fs_high` 0–100, `fs_radius` 0,5–2,0 (bước 0,05), `dnb_scale` {fine, medium, coarse}, `dnb_burn` 0–100, `dnb_contour` 0–100, `include_body` (mặc định tắt). Người dùng được kéo vượt trần level (Constitution 7.1: mức mạnh do người dùng chủ động); R06 cảnh báo.
- Nút một chạm Trước/Sau (giữ `\`), tắt lớp, Amount tổng hiển thị (Constitution 7.3).
### 6.2 i18n & tooltip
- **Key có sẵn:** `retouch.skin.smooth_mode`, `smooth_natural`, `smooth_medium`, `smooth_strong`, `smooth_amount`, `keep_texture`, `neutral_db`, `auto_db`.
- **Key mới (DEC-007):** `retouch.skin.mode_highpass`, `retouch.skin.mode_freqsep`, `retouch.skin.mode_neutral_gray`, `retouch.skin.mode_ai`, `retouch.skin.fs_low`, `retouch.skin.fs_high`, `retouch.skin.fs_radius`, `retouch.skin.dnb_scale`, `retouch.skin.dnb_burn`, `retouch.skin.dnb_contour`, `retouch.skin.include_body`, `retouch.skin.obs_view`, `retouch.skin.dnb_manual_dodge`, `retouch.skin.dnb_manual_burn`, `retouch.skin.dnb_flow`, `retouch.skin.restore_texture`; thông báo `retouch.skin.info_ai_unavailable`, `retouch.skin.info_face_too_small`, `retouch.skin.info_low_confidence`.
- **Tooltip mẫu:** `retouch.skin.mode_highpass.tooltip_short` = "Làm mờ loang nhỏ, giữ lỗ chân lông. Hợp hầu hết ảnh." (≤ 80 ký tự). `tooltip_long` nêu khoảng 20–40, mẹo kết hợp D&B, cảnh báo "trên 60 thường trông giả".
- **Sổ hướng dẫn:** `06-retouch-da#lam-min-da` (4 chế độ, ảnh minh họa tổng hợp/có release), `#giu-ket-cau` (TRS là gì), `#dodge-burn`, `#lop-quan-sat`.
### 6.3 Rào chắn thẩm mỹ & A11y
- Bảo vệ mắt/mày/môi/lỗ mũi/tóc qua mask M04 (không tắt được ở 1-click). Mặc định luôn dưới ngưỡng G-01; vượt trần do người dùng chủ động. R01 trung hòa sáng trung bình (REQ-R01-21) — không có "làm trắng" ẩn trong mịn da (09_BEAUTY §2.5).
- Tooltip `smooth_strong` hiện ghi "Da mịn như sứ, kiểu beauty và Douyin" — trái nguyên tắc "tự nhiên trước" (Concept §5.3); đề xuất sửa (Q7).
- A11y: mọi slider có bước bàn phím (←/→ 1, Shift 10), giá trị đọc được; lớp quan sát không phải tín hiệu duy nhất (có văn bản); giảm chuyển động tôn trọng.

## 7. Dữ liệu & hợp đồng
- `contracts/skin-common.md` — định nghĩa dùng chung R01–R03: đơn vị theo mặt, Oklab/CIELAB, `NG_σ`, dải P/T/M/C, ROI mặt + tile, TRS, `SkinMetrics`, thứ tự lớp da trong N15, giao thức công bằng Monk, hook R06.
- `contracts/skin_types.rs` — `SkinSmoothParams`, `DnbManualParams`, `SkinMode`, `DnbScale`, `SkinMetrics`, `BandSet`, trait `SkinSmoother`, `SkinMetricsProvider`, `SkinBackend`; struct GPU `SkinSmoothUniforms` (bytemuck).
- `contracts/skin_smooth.schema.json` — schema lớp `skin_smooth`, `dnb_manual` (thay phần tử `retouch_layer_envelope` của P02 bằng `oneOf` theo `type`).
- `contracts/ipc-retouch-skin.md` — `ret_apply_auto` (phần da), `ret_layer_upsert`, `ret_get_metrics` mở rộng, `ret_set_overlay` (đề xuất), mã lỗi.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M04 (`face_skin`, `protect`, `face_owner`, `low_confidence`, `mask_at`), M03 (`face_w`, vùng landmark má), P02 (node N15 — không còn chứa heal/clone/remove theo CHG-006; cache; A04 qua CHG-001), P04 (Oklab, ΔE00, Lab D50), P11 (pyramid, tile, halo), P13 (sidecar `retouch.layers`), M01 (định dạng nét cọ cho `dnb_manual` — SPEC-M01 (đề xuất)), F05 (i18n/tooltip), R06 (hiển thị cảnh báo; tới khi có R06, `SkinMetrics` chỉ hiển thị ở panel số đo).
- **Rủi ro:** (1) Gaussian theo mặt kém ở mặt rất nghiêng (`face_w` co) → σ nhỏ hơn thực, dùng `max(face_w, 0,75·face_h)` khi |yaw| > 30° (plan §2.3); (2) ảnh nhiễu ISO cao: nhiễu nằm trong dải P → TRS "giữ" cả nhiễu; R01 không khử nhiễu (P09); (3) BAP thiếu Monk 1–2, 9–10 (BLK-002, Q5); (4) tham số mặc định là ước lượng (09_BEAUTY) → hiệu chỉnh beta; (5) dải C không đổi nên mụn lớn/đốm lớn còn — đúng thiết kế (R02); (6) FTO: R01 chỉ dùng Gaussian/normalized convolution, nhưng mask đầu vào M04 dùng guided filter (RISK-018 vẫn mở cho M04).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Định nghĩa & ngưỡng TRS không thống nhất:** Concept §4.1 "variance high-freq", §4.2 G-01 = TRS < ngưỡng×0,9, G-02 = TRS < 0,15; 09_BEAUTY §8 G-01 "variance giảm > 70 %", G-02 "> 85 %"; 05_RETOUCH §7 `mean|L − G|`, vàng < 0,45, đỏ < 0,30. Spec chọn biên độ (mean |P|, σ = 0,006·W_f, ROI má, thang 384 px) + ngưỡng Concept §4.2 (biên độ 0,30 ≈ phương sai 0,09). Đề xuất DEC mới (DEC đề xuất R-1). — Imaging + QA + PO — trước Review
- [ ] Q2 — FR-080 "texture giữ ≥ 80 %" và US-056 "độ lệch luminance giảm 30 %" — spec đo "độ lệch chuẩn dải M+T" (không gồm khối C) và TRS ≥ 0,80 khi `texture` = 90; cần BA xác nhận cách hiểu. — BA + Imaging — S5
- [ ] Q3 — FR-094 "không đổi màu quá ΔE 2" — spec hiểu là phần màu (ΔH*ab ≤ 1, ΔC*ab ≤ 2), không gồm ΔL (vì D&B cố ý đổi L). — BA + Imaging — S5
- [ ] Q4 — Dữ liệu mẫu `06_DATA_MODEL` dùng `{"algo":"natural","params":{"smooth":0.45,"tex_keep":0.65,"dnb":0.3}}` (0–1); spec dùng `mode` + số nguyên 0–100 (khớp UI/Amount). Đã chốt bởi CHG-006 (REQ-P13-37: tham số retouch nguyên 0–100); 06_DATA_MODEL cập nhật khi P13 Approved. — Tech Lead — S5
- [ ] Q5 — Bộ BAP (Concept §4.3) chỉ Monk 3–8; gate R01 yêu cầu 4 nhóm gồm 1–3, 8–10 (BLK-002). Nguồn ảnh có release cho Monk 1–2, 9–10? Nếu thiếu: báo "không đủ dữ liệu", không được coi là đạt. — QA + PM — S5
- [ ] Q6 — Ngân sách §5 là đề xuất; CPU B+C 24MP ≤ 2,5 s vượt "≤ 1,5 s render đầy đủ" của NFR-010 (NFR chỉ nói high-pass). Xác nhận NFR-010 áp riêng chế độ A. — Tech Lead + QA — S5
- [ ] Q7 — Nhãn/tooltip: API `light/natural/studio` ↔ UI "Tự nhiên/Vừa/Mạnh" ↔ Concept "Nhẹ/Vừa/Cao" lệch tên ("natural" = mức 2 nhưng nhãn "Tự nhiên" = mức 1); tooltip `smooth_strong` "da mịn như sứ, kiểu Douyin" trái Concept §5.3. Đề xuất nhãn "Nhẹ/Vừa/Cao (ảnh viện)" và viết lại tooltip (DEC đề xuất R-4). — UX + Content + PO — S5
- [ ] Q8 — FR-093 (D&B tay, Must/MVP) chưa có spec sở hữu trong spec map; spec này nhận phần áp `dnb_manual`, phụ thuộc định dạng nét của M01 (đề xuất). PO xác nhận chủ sở hữu (DEC đề xuất R-6). — PO + Tech Lead — S4
- [ ] Q9 — FR-095 "Tạo khối khuôn mặt" (Could) — để R01 v0.2 hay R05 (landmark)? — PO — S6
- [ ] Q10 — Trần level (20/35/50) có phải trần cứng của slider không? Spec: không (chỉ mặc định + guardrail), theo BR-014 và Constitution 7.1 "mức mạnh do người dùng chủ động". — PO + UX — S5
- [ ] Q11 — Khi Context Profile `default_smoothing_pct` > trần level (vd. 1–2 cho kỷ yếu) — lấy level nào? Spec lấy `skin_retouch_level` số nguyên đầu tiên trong `context_profiles.json`; L04 cần chốt kiểu dữ liệu. — Trend Curator + L04 owner — S6
- [ ] Q12 — Hệ số 0,85/0,75/0,9 và cổng ngoại lai (3–6σ̂, 2,5–5σ̂) là điểm xuất phát `[ƯỚC LƯỢNG]`; hiệu chỉnh bằng BAP beta. — Imaging + Trend Curator — S6
