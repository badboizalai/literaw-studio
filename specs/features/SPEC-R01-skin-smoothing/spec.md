---
id: SPEC-R01
title: "Làm mịn da (High-pass · Tách tần số · Neutral-gray D&B tự động 中性灰), giữ kết cấu (TRS), mặc định theo retouch level 0–3, D&B tay, lớp quan sát và kiểm thử công bằng Monk"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — dải tần, Oklab, golden) · Trend Curator + UX (C — mặc định level, BAP) · QA (C — TRS, bias Monk) · Legal (C — FTO RISK-018)
refs:
  fr: [FR-079, FR-080, FR-081, FR-082, FR-083, FR-093, FR-094, FR-096, FR-128, FR-129]
  us: [US-055, US-056, US-057, US-058, US-059, US-064, US-066]
  nfr: [NFR-004, NFR-010, NFR-012, NFR-016, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-009, BR-010, BR-011, BR-014, BR-015, BR-034]
  imp: [IMP-RET-001, IMP-RET-002, IMP-RET-003, IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-023, DEC-031, DEC-033, DEC-037, DEC-040, DEC-045, DEC-058, DEC-062, DEC-063, DEC-071, DEC-072, DEC-073, DEC-074, DEC-077, DEC-078, DEC-085, DEC-088, DEC-089, DEC-151, DEC-154, DEC-160]
  risk: [RISK-006, RISK-007, RISK-018]
  blk: [BLK-002]
  depends: [SPEC-M01, SPEC-M03, SPEC-M04, SPEC-P02, SPEC-P04, SPEC-P11, SPEC-P13, SPEC-F04, SPEC-F05, SPEC-U04]
  consumers: [SPEC-R02, SPEC-R03, SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R01 — Làm mịn da, giữ kết cấu

> Thuật ngữ: Concept Clarity §2 (**Retouch**, **Mask**, **Guardrail**, **Retouch level 0–3**, Preview vs Export), §4 (Beauty Quality Model — trục B "Tự nhiên", **TRS**; §4.2 bảng level; §4.3 **BAP**). Hiến chương 4.1–4.2 (float tuyến tính, CPU tham chiếu), 7.1 (mặc định giữ kết cấu, có giới hạn trên), 7.3 (trước/sau, hoàn tác, hiển thị cường độ), 7.4 (đa dạng da), 9 (clean-room), 10 (test trước). Quyết định ràng buộc: **DEC-004** (mask Track A), **DEC-031** (gate bias ≤ 5 điểm %, mục tiêu ≤ 3), **DEC-033** (mask AI cache theo hash ảnh + model@version), **DEC-037/058** (dải bảo vệ da; R01 không dùng hue để chọn vùng — chỉ mask AI), **DEC-040** (guided filter vướng FTO → R01 **không** dùng guided filter), **DEC-045** (thống kê toàn cục tính một lần, dùng chung preview/export). Nguồn: `05_RETOUCH_ENGINE.md` §2, §7; `06-research/02_PHOTOSHOP_RETOUCH_WORKFLOW.md`; `03_CHINESE_TOOLS.md` §2; `08_TREND_CHINA.md` §3; `09_BEAUTY_STANDARDS_CONTEXT.md` §1, §4, §8. Định nghĩa dùng chung R01–R03 (đơn vị theo mặt, dải tần, TRS, thứ tự lớp, hook R06): `contracts/skin-common.md`.
>
> **Clean-room:** thuật toán dựng từ tài liệu công khai — high-pass/tách tần số/neutral-gray D&B theo mô tả quy trình Photoshop công khai (Fstoppers, Creative Bloq, zcool, jb51 — chỉ mô tả kỹ thuật), Gaussian chuẩn hóa có mặt nạ theo *normalized convolution* (Knutsson & Westin 1993), lọc Gauss đệ quy (Young & van Vliet 1995), Oklab (Ottosson 2020). Hành vi của DR5, PixCake, Retouch4me, Portraiture **chỉ** được mô tả như tham chiếu quan sát được (mức mịn, giữ lỗ chân lông); không đọc/chép mã, model, preset hay binary của chúng.

## 1. Bối cảnh & mục tiêu
Làm mịn da (磨皮) là thao tác retouch được dùng nhiều nhất trong ảnh viện, cưới, kỷ yếu; cũng là nguyên nhân số một của "da nhựa/búp bê sứ" (RISK-007, 08_TREND_CHINA §3). R01 cung cấp **ba chế độ trong v1** trên cùng một nền toán học: phân rã độ sáng Oklab của vùng da thành 4 dải tần **tính theo kích thước khuôn mặt** — vi kết cấu (lỗ chân lông) P, loang mịn T, loang vừa M, khối C — và chỉ làm suy giảm dải cần thiết: **A. High-pass** (保留细节磨皮, giảm T), **B. Tách tần số** (高低频, điều khiển riêng T và M), **C. Neutral-gray D&B tự động** (中性灰, sửa lệch sáng–tối bất thường có ngưỡng, giữ khối). Một slider **Giữ kết cấu** chung điều khiển dải P, đo bằng **TRS**. Mặc định theo retouch level 0–3 của Concept §4.2 và Context Profile, luôn dưới ngưỡng guardrail; R01 xuất số đo cho R06 cảnh báo. Thêm D&B bằng tay (FR-093) và lớp quan sát (FR-096).

Người hưởng lợi: retoucher ảnh viện (1 click mức Vừa cho cả album — US-055), photographer cưới (cảnh báo trước khi da nhựa — US-066), khách hàng (ảnh vẫn "là mình"), người da ngăm/da sáng (kết quả tương đương, không ngầm làm trắng).

## 2. Phạm vi
- **Trong phạm vi:**
  - Phân rã dải P/T/M/C bằng Gaussian chuẩn hóa có mặt nạ (không lấy mẫu ngoài da → không quầng ở tóc/mắt/môi), đơn vị σ theo `face_w` của từng mặt (`skin-common.md` §2–3).
  - Chế độ A, B, C (thuật toán đầy đủ, CPU f32 tham chiếu + WGSL), kết hợp A+C và B+C trong một lớp; slider Amount, Giữ kết cấu, tham số riêng mỗi chế độ; khoảng, mặc định, bước.
  - Mặc định theo **retouch level 0–3** và Context Profile (`skin_retouch_level`, `default_smoothing_pct`); ánh xạ `ret_apply_auto{level}`.
  - Lớp `dnb_manual` (D&B bằng tay, Flow thấp, hoàn tác từng nét) — dùng codec và raster nét cọ của SPEC-M01.
  - Lớp quan sát D&B (grayscale tương phản cao) — FR-096.
  - **TRS** và số đo phụ (entropy, phương sai chroma, độ giảm loang, độ lệch sáng trung bình) theo mặt; hook cho R06 (G-01, G-02, G-07, G-10); hành động "Khôi phục kết cấu".
  - Áp theo mặt (đa mặt) hoặc vùng do người dùng chọn bằng mask cọ, tile export không đường nối, preview ≈ export.
  - Kiểm thử: golden, TRS theo level, property (identity/đơn điệu), hiệu năng, **công bằng theo Monk**, BAP.
- **Ngoài phạm vi (Out of scope):**
  - Mask da và bộ phận (SPEC-M04), landmark/`face_w` (SPEC-M03), cọ/combine mask (SPEC-M01).
  - Xóa mụn/khuyết điểm, nếp nhăn, quầng thâm (SPEC-R02); đều màu, đỏ da, tông da 冷白皮/暖白皮/奶油肌 (SPEC-R03) — R01 **chỉ đổi L** (Oklab), không đổi a, b.
  - Hiển thị/ngưỡng cảnh báo guardrail và Context Profile UI (SPEC-R06, SPEC-L04) — R01 chỉ cung cấp số đo + mặc định.
  - **Hoãn sau v1:** tạo khối khuôn mặt theo landmark (FR-095, DEC-077), lựa chọn và backend/model mịn da AI (FR-082; giữ đọc `mode:"ai"` theo REQ-R01-20), điều khiển mịn da thân/cổ, lớp quan sát Contrast Curve và sắp xếp lại lớp da. Grayscale quan sát cơ bản thuộc FR-080.
  - Batch retouch theo nhóm người (SPEC-U08), preset/Amount 0–200 (SPEC-L01).
  - Guided filter, bilateral, local Laplacian trong R01 (DEC-040/RISK-018).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R01-01 | Ubiquitous | Mọi phép làm mịn SHALL chạy trên **L của Oklab** (từ working linear Rec.2020 D65 qua `OklabWork` của `literaw-color`), giữ nguyên a, b; hệ thống SHALL đổi về Rec.2020 chỉ khi α·ΔL khác 0, còn lại giữ nguyên bit đầu vào. α = trọng số `face_skin` từ A04 hoặc mask cọ do người dùng chọn, nhân `opacity/100` của lớp. | 03_COLOR §5, Constitution 4.1, FR-079 |
| REQ-R01-02 | Ubiquitous | Mọi bán kính tự động SHALL tính theo `W_f` từ `Face.face_w_px` của mặt sở hữu pixel (M04 `face_owner`) tại mức render. Dùng σ_P = 0,006·W_f, σ_T = 0,016·W_f·fs_radius (fs_radius = 1 ngoài B), σ_C = 0,08·W_f và P = L − B0, T = B0 − B1, M = B1 − B2, C = B2 với Bk = NG_σk(L; s_f), dùng giá đỡ theo `skin-common.md` §3; tổng P + T + M + C SHALL bằng L (sai số ≤ 1e-6). | FR-081, 05_RETOUCH §2.1 |
| REQ-R01-03 | Ubiquitous | Slider **Giữ kết cấu** `texture` ∈ [0,100] SHALL áp cho mọi chế độ hệ số dải P `g_P = 1 − s·(1 − texture/100)` (s = `amount`/100); `texture = 100` ⇒ số hạng `(g_P − 1)·P` SHALL bằng 0 tuyệt đối trước khi tái hợp. | FR-083, US-059, CHG-0082 |
| REQ-R01-04 | Ubiquitous | Chế độ **A (High-pass)** SHALL tính `ΔL_A = −s·0,85·e_T·T + (g_P − 1)·P` với cổng ngoại lai `e_T = 1 − smoothstep(3, 6, abs(T)/max(σ̂_T, 1e-6))` (σ̂_T = 1,4826·MAD của T trên giá đỡ da của mặt). Trước khi tái hợp, biên độ T giảm tối đa 85 %, số hạng M và C bằng 0. | FR-079, US-055, CHG-0082 |
| REQ-R01-05 | Ubiquitous | Chế độ **B (Tách tần số)** SHALL tính `ΔL_B = −s·(w_low·0,75·e_M·M + w_high·0,85·e_T·T) + (g_P − 1)·P` với `w_low = fs_low/100`, `w_high = fs_high/100`, `e_M = 1 − smoothstep(2,5; 5; abs(M)/max(σ̂_M, 1e-6))`; `fs_radius` ∈ [0,5; 2,0] SHALL dời điểm tách σ_T; số hạng C (khối) SHALL bằng 0 trước khi tái hợp. | FR-081, US-057, CHG-0082 |
| REQ-R01-06 | Ubiquitous | Chế độ **C (Neutral-gray D&B tự động)** SHALL: (1) tính R = NG_σR(L), σ_R = {0,015; 0,03; 0,06}·W_f theo `dnb_scale` = {fine, medium, coarse}; (2) D = B0 − R, D_eff = D − p·NG_2σR(D), p = `dnb_contour`/100; (3) σ̂_D = 1,4826·MAD(D_eff); (4) H = −D_eff·smoothstep(0,4; 1,2; abs(D_eff)/max(σ̂_D, 1e-6))·w_db, với w_db = 1 khi D_eff ≤ 0 (dodge), = `dnb_burn`/100 khi D_eff > 0 (burn); (5) tính H_s = NG_{0,004·W_f}(H − mean_α(H)) ở ROI chuẩn dùng chung; (6) ở mức đích tính G_s = clamp((0,9·dnb/100)·H_s, −b, b) với b = min(0,12; 0,25·max(B1, 0)); (7) ΔL_C = w_t·G_s, w_t = smoothstep(0,02; 0,10; B1)·(1 − smoothstep(0,92; 1,0; B1)). | FR-080, FR-094, US-056, US-064, 05_RETOUCH §2.3 |
| REQ-R01-07 | Ubiquitous | Một lớp `skin_smooth` mới SHALL có `mode` ∈ {`highpass`, `freqsep`, `neutral_gray`} và `dnb` ∈ [0,100]. Với A/B và `dnb` > 0, cộng ΔL_C vào ΔL_A hoặc ΔL_B từ **cùng** đầu vào (dải P áp một lần); với C, ΔL = ΔL_C + (g_P − 1)·P, `dnb` là cường độ chính. Đọc `ai` theo REQ-R01-20. | 05_RETOUCH §2.4 |
| REQ-R01-08 | Event | WHEN gọi `ret_apply_auto`, hệ thống SHALL tạo/cập nhật một lớp `skin_smooth` mỗi mặt đủ điều kiện theo §6.1. Dùng level gửi trong lệnh; khi áp mặc định ngữ cảnh, caller đọc level nguyên từ profile rồi ánh xạ theo bảng (level 0 xóa lớp tự động đã chọn). Nếu có `default_smoothing_pct` của profile, amount = min(làm tròn phần trăm, trần level). | Concept §4.2, BR-008, BR-009, BR-010, FR-128, US-055 |
| REQ-R01-09 | Ubiquitous | Ở mặc định, TRS của từng mặt có số đo hợp lệ trong bộ đánh giá SHALL ≥ TRS_min(level) = {1,00; 0,75; 0,55; 0,40}. Trung bình ở level 1–3 SHALL ≥ TRS_min + 0,10; level 0 là baseline identity với TRS = 1,00. Mặc định SHALL không kích hoạt G-01 (TRS < 0,9·TRS_min). | Concept §4.2, Constitution 7.1, BR-011 |
| REQ-R01-10 | Ubiquitous | Hệ thống SHALL tính **TRS** theo `skin-common.md` §5: TRS = E(P_out)/E(P_in), E(X) = Σα·abs(X) / Σα trên ROI má (face_skin ∩ đa giác má). Đo ở W_f = 384 px, từ tầng nhỏ nhất đủ mẫu, hoặc ở thang gốc nếu mặt nhỏ hơn. Gắn `trs_reliable = false` khi thiếu mẫu theo §5. P_in lấy trước N15, P_out sau toàn bộ lớp da R01–R03, trước R04/R05. Kết quả SHALL độc lập zoom. | Concept §4.1–4.2, 05_RETOUCH §7 |
| REQ-R01-11 | Event | WHEN tham số đổi, hệ thống SHALL cập nhật `SkinMetrics` theo mặt sau debounce; `ret_get_metrics` SHALL đọc số đo của phiên bản hiện tại. Hợp đồng Rust dùng snake_case; IPC dùng camelCase. R06 sở hữu cảnh báo và mức độ guardrail. | FR-129, US-066, IMP-RET-010 |
| REQ-R01-12 | Event | WHEN R06 (hoặc người dùng) yêu cầu "Khôi phục kết cấu {pct}", hệ thống SHALL tăng `texture` của các lớp `skin_smooth` của mặt đó thêm pct (trần 100) trong **một** bước lịch sử. | 05_RETOUCH §7, BR-011 |
| REQ-R01-13 | State | WHILE `face_skin` có `low_confidence` hoặc thiếu plane, `ret_apply_auto` SHALL bỏ qua mặt với lý do `ai_low_confidence` hoặc `no_face`; trường hợp thiếu model dùng lỗi đã có theo hợp đồng IPC. `ret_layer_upsert` thủ công SHALL cho phép dùng plane độ tin cậy thấp với thông báo hoặc dùng mask cọ khi thiếu mask AI. | REQ-M04-08, Constitution 7.4 |
| REQ-R01-14 | Unwanted | IF `Face.face_w_px` gốc < 64 px THEN hệ thống SHALL bỏ qua mặt đó khi làm mịn (`face_too_small`). IF lớp dùng mask cọ không gắn mặt THEN W = 0,2·cạnh ngắn ảnh và kết quả SHALL đánh dấu `scale_fallback` (IPC `scaleFallback`). | REQ-M03-06 |
| REQ-R01-15 | Ubiquitous | Hệ thống SHALL chuẩn bị dải thô trên ROI mặt chuẩn từ đầu vào trước lớp, cạnh dài ≤ 1024 px, dùng chung preview/export, theo khóa trong `skin-common.md` §4. Dải mịn B0 tính theo tile với halo đủ cho bán kính Gaussian hữu hạn ⌈3·σ_P⌉ trở lên. Preview vs export cùng kích thước SHALL ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98; export tile vs full-frame ΔE00 max ≤ 0,1. | DEC-045, NFR-039, BR-034, Concept §2 |
| REQ-R01-16 | Ubiquitous | Hệ thống SHALL có CPU f32 tham chiếu (tích lũy f64); WGSL SHALL khớp CPU với p99 sai khác ΔL ≤ 2e-4; chạy lại cùng đầu vào và mask cache trên cùng thiết bị SHALL bit-identical. Ngưỡng sai khác ảnh xuất giữa GPU của NFR-034 vẫn áp dụng tại đầu ra pipeline. | Constitution 4.2, NFR-034, DEC-033 |
| REQ-R01-17 | State | WHILE kéo slider ghép dải (`amount`, `texture`, `dnb`, `fs_low`, `fs_high`) với cache sẵn, frame preview SHALL đạt p95 ≤ 16/33/60 ms (Tier A/B/C); chỉnh bán kính, scale hoặc shape D&B chuẩn bị lại ở nền. Với High-pass 24MP trên Tier B, cập nhật preview SHALL ≤ 80 ms và render đủ ≤ 1,5 s (NFR-010); tổ hợp B+C dùng ngân sách riêng §5. | NFR-004, NFR-010, DEC-023 |
| REQ-R01-18 | Event | WHEN vẽ nét `dnb_manual` (dodge/burn, `flow_pct` ∈ [0,5; 10], mặc định 2), hệ thống SHALL tái dùng `lrs1` và dab của M01, cộng G_m = Σ sign·(flow_pct/100)·0,1·footprint, kẹp trị tuyệt đối G_m ≤ 0,15 và áp ΔL = w_t·G_m. Mặc định `skin_only = true` và ngoài mask không đổi. Mỗi nét SHALL là một bước hoàn tác. | FR-093, US-064 |
| REQ-R01-19 | Optional | WHERE người dùng bật lớp quan sát D&B xám bằng control bàn phím/trỏ (`ret_set_overlay`, `dnb_observe`), viewer SHALL hiển thị V = clamp(0,5 + 0,15·(B0 − R)/max(σ̂_D, 1e-6), 0, 1) trên da, ngoài da 0,5. Trạng thái chỉ thuộc viewer của phiên, giữ nguyên chỉnh sửa và ảnh xuất. | FR-080, FR-096, US-056 |
| REQ-R01-20 | Unwanted | IF đọc lớp lưu `mode:"ai"` THEN v1 SHALL render bằng `freqsep` với cùng `amount`/`texture` và thông báo info i18n, giữ nguyên giá trị trên đĩa. UI và lệnh tạo lớp dùng ba chế độ v1. Backend/model hoãn sau v1; để bật sau này cần LicenseGate, gate bias và BAP thắng mù ≥ 60 % so với A trên 50 ảnh. | FR-082, US-058, BR-032 |
| REQ-R01-21 | Ubiquitous | Ở mọi chế độ và level mặc định, trung bình độ sáng da mỗi mặt SHALL không đổi quá 0,005 theo trị tuyệt đối của ΔL̄ (Oklab) và 1° theo trị tuyệt đối của Δh_ab trung bình (CIELAB D50) — R01 SHALL không ngầm làm sáng/làm xám da. | Constitution 7.4, 09_BEAUTY §2.5 |
| REQ-R01-22 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (nhóm 1–3, 4–5, 6–7, 8–10): ở mặc định mỗi level, chênh TRS trung bình giữa các nhóm SHALL ≤ 0,05 (gate) / mục tiêu ≤ 0,03, chênh `uneven_reduction` ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu), và BAP SHALL không có nhóm nào thấp hơn trung bình > 0,5 điểm ở trục "tự nhiên"/"da đẹp"; vượt gate → không bật mặc định level đó. | DEC-031, Concept §4.3, Constitution 7.4 |
| REQ-R01-23 | Ubiquitous | Hệ thống SHALL lưu lớp trong `retouch.layers[]` ở gốc sidecar v3, tương ứng `/retouch/layers` của P02 params/2 trong bộ nhớ. Payload chi tiết theo `contracts/skin_smooth.schema.json`; `ai` và `face_ref` ở cấp lớp, mask cọ tham chiếu `mask.ref`, không nhúng pixel. Áp thứ tự cố định DEC-074; `enabled` và `opacity` theo phong bì P02. Đọc lớp cũ theo plan §5. | BR-015, Constitution 7.3, REQ-P13-03, REQ-P13-28, REQ-P13-37 |
| REQ-R01-24 | Ubiquitous | Mọi control R01 SHALL có key i18n 4 trường (DEC-007) dưới `retouch.skin.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), điều khiển được bằng bàn phím, có aria-label; văn bản SHALL không gắn tông da với "đẹp/xấu". | Constitution 5–6, 11, NFR-056, 09_BEAUTY §2.3 |
| REQ-R01-25 | Ubiquitous | Dữ liệu trung gian (dải, thống kê, số đo) SHALL chỉ tồn tại cục bộ; log không chứa toạ độ mặt, thống kê màu da, đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R01-01** (REQ-R01-01, REQ-R01-23)
  - Given ảnh bất kỳ và lớp `skin_smooth` với mask α = 0 hoặc `amount` = 0 và `dnb` = 0, When render CPU và GPU, Then đầu ra bit-identical với đầu vào N15; Given `enabled = false`, Then bit-identical; Given mask α > 0, Then a, b Oklab của mọi pixel đổi ≤ 1e-6.
  - Kiểm chứng: TC-UNIT-RET-001, TC-UNIT-RET-002, TC-GOLD-SKIN-003
- **AC-R01-02** (REQ-R01-02)
  - Given ảnh tổng hợp (nhiễu hồng + đốm + gradient khối) trên mask da, When phân rã, Then |P+T+M+C − L| ≤ 1e-6; pixel ngoài giá đỡ không ảnh hưởng Bk của pixel trong (thay giá trị ngoài da bằng 0 hoặc 10 → Bk trong da đổi ≤ 1e-5); cùng cảnh render ở 24MP và 61MP (W_f tỉ lệ) cho năng lượng P/T/M tương đối lệch ≤ 3 %.
  - Kiểm chứng: TC-UNIT-SKIN-001, TC-UNIT-SKIN-002, TC-GOLD-SKIN-003
- **AC-R01-03** (REQ-R01-03)
  - Given `texture = 100`, When kiểm từng dải trước khi tái hợp, Then số hạng P bằng 0 tuyệt đối.
  - Given mỗi chế độ, `amount` 0…100 và `texture` 0…100 (lưới 11×11), When đo TRS trên ảnh SYN-SKIN đã tái hợp, Then TRS đơn điệu không tăng theo `amount` và không giảm theo `texture`. Ở chế độ A, TRS ≥ 0,88 khi `texture = 100` và TRS ≥ 0,62 khi `texture = 70` ở mọi `amount`. Ngưỡng đầu ra B/C thực hiện theo [CHG-0082](../../changes/CHG-0082-r01-highpass-band-metrics/proposal.md).
  - Kiểm chứng: TC-UNIT-RET-002, TC-UNIT-SKIN-003, TC-GOLD-SKIN-003
- **AC-R01-04** (REQ-R01-04, REQ-R01-05)
  - Given s = 1 và cổng ngoại lai mở hoàn toàn, When kiểm từng dải trước khi tái hợp, Then A có số hạng T = −0,85·T, M = C = 0; B có số hạng M = −w_low·0,75·M, T = −w_high·0,85·T, C = 0 (sai số float ≤ 1e-6).
  - Given SYN-SKIN, When đo ảnh đã tái hợp ở chế độ A với `amount = texture = 100` (tái phân rã với cùng giá đỡ, năng lượng `E(X) = Σα·X²`), Then năng lượng T giảm ≥ 55 %, năng lượng M đổi ≤ 15 %, năng lượng C đổi ≤ 2 % và một đốm 8σ̂_T còn lại ≥ 60 % biên độ. Ngưỡng đầu ra B thực hiện theo [CHG-0082](../../changes/CHG-0082-r01-highpass-band-metrics/proposal.md).
  - Kiểm chứng: TC-UNIT-SKIN-004, TC-UNIT-SKIN-005, TC-GOLD-SKIN-003
- **AC-R01-05** (REQ-R01-06, REQ-R01-21)
  - Given bộ G3 (30 chân dung, mask golden cố định), When chế độ C `dnb` = 30/50/80 (`texture` = 90), Then độ lệch chuẩn dải M+T trong da giảm lần lượt 20–28 %, 28–36 %, 34–40 % (mức giữa bao gồm 30 % của US-056), TRS ≥ 0,80, |ΔL̄| ≤ 0,005. Trung bình có trọng số của |ΔH*ab| ≤ 1,0, |ΔC*ab| ≤ 2,0 và ΔE00 khi cố định L* ≤ 2 (FR-094, `skin-common.md` §1); không pixel nào |ΔL| > 0,12 trong riêng C.
  - Kiểm chứng: TC-GOLD-DB-001, TC-UNIT-DB-001
- **AC-R01-06** (REQ-R01-07, REQ-R01-08, REQ-R01-09)
  - Given bộ BAP (≥ 60 chân dung) và Context Profile `wedding` (level 2, 35 %), `prewedding` (2, 45 % → trần 35), `graduation` (1, 25 % → trần 20) và `beauty_ad` (3, 50 %), When `ret_apply_auto` theo từng level, Then lớp có đúng tham số bảng §6.1 (amount = min(ctx, trần)); 100 % mặt có số đo hợp lệ đạt TRS_min, trung bình level 1–3 ≥ TRS_min + 0,10, level 0 bit-identical (TRS = 1,00), không mặt nào kích hoạt G-01.
  - Kiểm chứng: TC-INT-SKIN-001, TC-GOLD-SKIN-001
- **AC-R01-07** (REQ-R01-10, REQ-R01-11)
  - Given cùng ảnh xem ở fit-screen, 100 % và export 24MP, When đọc `ret_get_metrics`, Then TRS lệch ≤ 0,01 giữa các lần (độc lập zoom); mặt có W_f gốc < 384 px trả `trsReliable = false` ở IPC; R06 mock nhận đủ trường `SkinMetrics`; R01 không phát cảnh báo chất lượng riêng.
  - Kiểm chứng: TC-UNIT-SKIN-006, TC-INT-SKIN-002, TC-GOLD-SKIN-001
- **AC-R01-08** (REQ-R01-12)
  - Given lớp `texture` = 40, When "Khôi phục kết cấu 15", Then `texture` = 55, lịch sử tăng đúng 1 bước, TRS tăng; `texture` = 95 → 100 (kẹp).
  - Kiểm chứng: TC-INT-SKIN-003, TC-GOLD-SKIN-001
- **AC-R01-09** (REQ-R01-13, REQ-R01-14)
  - Given ảnh có mặt bị che 50 % (`low_confidence`), mặt `face_w` = 50 px và ảnh không có mặt + mask cọ, When `ret_apply_auto{level:"natural"}` rồi `ret_layer_upsert` thủ công, Then mặt che và mặt nhỏ không có lớp tự động (lý do trả về đúng), lớp thủ công trên mask cọ dùng W = 0,2·cạnh ngắn và có `scaleFallback` trong phản hồi.
  - Kiểm chứng: TC-INT-SKIN-004, TC-GOLD-SKIN-002
- **AC-R01-10** (REQ-R01-15)
  - Given ảnh 61MP 1 mặt và ảnh cưới 6 mặt, When export tile 1024² và full-frame với level 3, Then ΔE00 max ≤ 0,1 tại biên tile; preview fit-screen vs export thu nhỏ cùng kích thước ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98; không quầng sáng/tối ở viền tóc–da, mắt, môi (ΔL dải 2 px quanh biên mask ≤ 0,01).
  - Kiểm chứng: TC-INT-SKIN-005, TC-GOLD-SKIN-002
- **AC-R01-11** (REQ-R01-16)
  - Given G3 + SYN-SKIN, When so CPU f32 và GPU (3 adapter-class), Then |ΔL| p99 ≤ 2e-4, so golden ΔE00 mean ≤ 0,20, p95 ≤ 0,6, SSIM ≥ 0,99 (bảng golden "Skin smooth / retouch"); hai lần chạy cùng thiết bị bit-identical.
  - Kiểm chứng: TC-GOLD-SKIN-003, TC-UNIT-SKIN-007
- **AC-R01-12** (REQ-R01-17)
  - Given 24MP 1 mặt và 61MP 6 mặt trên máy Tier A/B/C, When kéo `amount` 100 lần, Then frame p95 ≤ 16/33/60 ms; thêm lớp High-pass lần đầu ≤ 80 ms preview Tier B; render 24MP đầy đủ ≤ 1,5 s Tier B cho A, B+C theo ngân sách riêng §5.
  - Kiểm chứng: TC-PERF-SKIN-001, TC-PERF-SKIN-002
- **AC-R01-13** (REQ-R01-18)
  - Given 20 nét dodge `flow_pct` 2 % chồng nhau, When render, Then |G_m| ≤ 0,15, chuyển mượt (không bậc > 0,005 L giữa pixel kề), Ctrl+Z gỡ đúng từng nét; `skin_only` = true ⇒ ngoài da không đổi.
  - Kiểm chứng: TC-GOLD-DB-002, TC-E2E-DB-001
- **AC-R01-14** (REQ-R01-19)
  - Given lớp quan sát bật, When chụp viewer, Then vùng da hiển thị V theo công thức (sai số ≤ 1/255), ngoài da xám 0,5, tham số và `paramsVersion` không đổi; tắt bằng cùng phím.
  - Kiểm chứng: TC-E2E-DB-002, TC-GOLD-DB-001
- **AC-R01-15** (REQ-R01-20)
  - Given không có model AI mịn da, When mở UI và mở sidecar có `mode:'ai'`, Then lựa chọn `ai` không hiển thị, ảnh render bằng `freqsep` cùng `amount`/`texture`, có `info` i18n, sidecar giữ `mode:"ai"`; upsert chọn mới `ai` trả `E_INVALID_ARG`.
  - Kiểm chứng: TC-INT-SKIN-006, TC-GOLD-SKIN-003
- **AC-R01-16** (REQ-R01-21, REQ-R01-22)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt có release/nhóm, thiếu mẫu thì báo "không đủ dữ liệu" và gate chưa đạt), When áp mặc định level 1–3, Then chênh TRS trung bình ≤ 0,05 (gate) và báo cáo so mục tiêu 0,03; chênh `uneven_reduction` ≤ 5 điểm %; mọi nhóm |ΔL̄| ≤ 0,005 và |Δh_ab| ≤ 1°; báo cáo CI95 bootstrap.
  - Kiểm chứng: TC-GOLD-SKIN-004
- **AC-R01-17** (REQ-R01-22, REQ-R01-09)
  - Given BAP §4.3 (≥ 30 người xem, biến thể mặc định / ×1,5 / tham chiếu retoucher), When chấm, Then mặc định ≥ tham chiếu − 0,3 ở trục tự nhiên & da, thắng "quá tay" ≥ 70 % cặp, không nhóm Monk nào thấp hơn trung bình > 0,5.
  - Kiểm chứng: TC-E2E-SKIN-001, TC-GOLD-SKIN-004
- **AC-R01-18** (REQ-R01-24)
  - Given locale vi/en, When CI i18n + tooltip lint, Then mọi control R01 có đủ 4 trường, tooltip ngắn ≤ 80 ký tự, điều hướng Tab/phím mũi tên và aria-label đọc được với NVDA.
  - Kiểm chứng: TC-E2E-SKIN-002
- **AC-R01-19** (REQ-R01-25)
  - Given log `trace` + proxy đếm mạng, When áp level 3 cho 20 ảnh, Then 0 byte mạng; log không chứa toạ độ mặt, σ̂/mean màu da, đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-SKIN-007

## 5. Ngân sách phi chức năng
Ngân sách nghiệm thu, đo ở T-R01-12. NFR-010 áp cho High-pass; B+C có ngân sách riêng. Ảnh 24MP, 1 mặt `face_w` ≈ 1500 px gốc, p95, mask đã cache.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Kéo slider (recombine, dải thô cache), frame tổng | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-SKIN-001 |
| Phần R01 trong frame preview (fit-screen, level 3) | ≤ 3 ms | ≤ 8 ms | ≤ 20 ms | ≤ 60 ms | TC-PERF-SKIN-001 |
| Lần đầu thêm lớp (dải thô + thống kê ROI ≤ 1024) | ≤ 30 ms | ≤ 80 ms | ≤ 200 ms | ≤ 400 ms | TC-PERF-SKIN-002 |
| Render đầy đủ 24MP (A và tổ hợp B+C, tile) | ≤ 0,4 s | ≤ 1,0 s | ≤ 2,5 s | ≤ 1,5 s (A) / ≤ 2,5 s (B+C) | TC-PERF-SKIN-002 |
| Mỗi mặt thêm (preview) | +1 ms | +3 ms | +8 ms | +25 ms | TC-PERF-SKIN-002 |
| TRS + SkinMetrics mỗi mặt (crop W_f = 384) | ≤ 2 ms | ≤ 5 ms | ≤ 12 ms | ≤ 20 ms | TC-PERF-SKIN-003 |
| Batch 100 ảnh mặc định (phần R01) | — | ≤ 3 phút | — | — | TC-PERF-SKIN-004 (đóng góp NFR-012 ≤ 15 phút) |
- **VRAM:** dải thô f16 4 plane/ROI mặt ≤ 1024² ⇒ ≤ 8 MB/mặt; dải mịn theo tile; đỉnh R01 ≤ 96 MB @61MP (trong NFR-018). **RAM CPU:** đỉnh ≤ 300 MB @61MP (NFR-016/017 còn dư).
- **Chất lượng:** golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99; tile vs full max ≤ 0,1; preview vs export p95 ≤ 1,0; CPU vs GPU |ΔL| p99 ≤ 2e-4.
- **Thẩm mỹ:** TRS mặc định ≥ TRS_min(level) (100 % mặt có số đo hợp lệ), trung bình level 1–3 ≥ TRS_min + 0,10; level 0 = 1,00; BAP §4.3 đạt; bias Monk ≤ 0,05 TRS / ≤ 5 điểm % (gate DEC-031).

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định theo retouch level (Concept §4.2) — dùng cho `ret_apply_auto`
| Level | API `level` | Nhãn UI (dùng lại key) | mode | amount (trần) | texture | dnb | fs_low/fs_high | dnb_scale/burn/contour | TRS_min | g_P dự kiến |
|---|---|---|---|---|---|---|---|---|---|---|
| 0 | — | (không lớp) | — | 0 | — | — | — | — | 1,00 | 1,00 |
| 1 | `light` | Nhẹ · `retouch.skin.smooth_natural` | highpass | 20 (≤ 20) | 85 | 0 | — | — | 0,75 | 0,97 |
| 2 | `natural` | Vừa · `retouch.skin.smooth_medium` | highpass | 35 (≤ 35) | 70 | 30 | — | medium/70/50 | 0,55 | 0,90 |
| 3 | `studio` | Cao (ảnh viện) · `retouch.skin.smooth_strong` | freqsep | 50 (≤ 50) | 55 | 50 | 80/60 | medium/70/50 | 0,40 | 0,78 |
- Slider thủ công: `amount` 0–100 (bước 1, mặc định theo level), `texture` 0–100, `dnb` 0–100, `fs_low`/`fs_high` 0–100, `fs_radius` 0,5–2,0 (bước 0,05), `dnb_scale` {fine, medium, coarse}, `dnb_burn` 0–100, `dnb_contour` 0–100. Người dùng được kéo vượt trần level (Constitution 7.1: mức mạnh do người dùng chủ động); R06 cảnh báo.
- Nút một chạm Trước/Sau (giữ `\`), tắt lớp, Amount tổng hiển thị (Constitution 7.3).
- Giá trị thập phân của `default_smoothing_pct` trong hợp đồng L04/R06 được làm tròn đến số nguyên gần nhất trước khi kẹp trần. Dữ liệu nguồn `context_profiles.json` dùng `skin_retouch_level`; bộ phân giải L04/R06 dùng `retouch.retouch_level_default` (u8, 0–3). Áp level tường minh vẫn dùng lựa chọn người dùng; chọn profile riêng không đổi ảnh (DEC-095).

### 6.2 i18n & tooltip
- **Key có sẵn:** `retouch.skin.smooth_mode`, `smooth_natural`, `smooth_medium`, `smooth_strong`, `smooth_amount`, `keep_texture`, `neutral_db`, `auto_db`.
- **Key mới (DEC-007):** `retouch.skin.mode_highpass`, `retouch.skin.mode_freqsep`, `retouch.skin.mode_neutral_gray`, `retouch.skin.fs_low`, `retouch.skin.fs_high`, `retouch.skin.fs_radius`, `retouch.skin.dnb_scale`, `retouch.skin.dnb_burn`, `retouch.skin.dnb_contour`, `retouch.skin.obs_view`, `retouch.skin.dnb_manual_dodge`, `retouch.skin.dnb_manual_burn`, `retouch.skin.dnb_flow`, `retouch.skin.restore_texture`; Nhãn History cho áp tự động dùng `common.history.retouch_apply` theo P13; thêm vi/en ở T-R01-11. Thông báo (chuỗi thường) `retouch.skin.info_ai_unavailable`, `retouch.skin.info_face_too_small`, `retouch.skin.info_low_confidence`. Lỗi IPC dùng `common.error.*` theo F04, DEC-011/154.
- **Tooltip mẫu:** `retouch.skin.mode_highpass.tooltip_short` = "Làm mờ loang nhỏ, giữ lỗ chân lông. Hợp hầu hết ảnh." (≤ 80 ký tự). `tooltip_long` nêu khoảng 20–40, mẹo kết hợp D&B, cảnh báo "trên 60 thường trông giả".
- **Sổ hướng dẫn:** `06-retouch-da#lam-min-da` (3 chế độ, ảnh minh họa tổng hợp/có release), `#giu-ket-cau` (TRS là gì), `#dodge-burn`, `#lop-quan-sat`.
### 6.3 Rào chắn thẩm mỹ & A11y
- Bảo vệ mắt/mày/môi/lỗ mũi/tóc qua mask M04 (không tắt được ở 1-click). Mặc định luôn dưới ngưỡng G-01; vượt trần do người dùng chủ động. R01 trung hòa sáng trung bình (REQ-R01-21) — không có "làm trắng" ẩn trong mịn da (09_BEAUTY §2.5).
- T-R01-11 cập nhật nhãn, tooltip chế độ/mức và guide vi/en. Tooltip ngắn mức Cao: “Giảm loang rõ hơn. Xem ở 100% để kiểm tra kết cấu da.” Tooltip dài nêu mặc định 50/55, xem trước/sau và hạ mức khi mất chi tiết (Concept §5.3).
- A11y: mọi slider có bước bàn phím (←/→ 1, Shift 10), giá trị đọc được; lớp quan sát không phải tín hiệu duy nhất (có văn bản); giảm chuyển động tôn trọng.

## 7. Dữ liệu & hợp đồng
- `contracts/skin-common.md` — định nghĩa dùng chung R01–R03: Oklab/CIELAB, dải P/T/M/C, ROI/tile/cache, TRS, `SkinMetrics`, thứ tự lớp N15, gate Monk, hook R06.
- `contracts/skin_types.rs` — tham số, `SkinMetrics`, CPU tham chiếu và uniforms GPU.
- `contracts/skin_smooth.schema.json` — hai biến thể chi tiết bổ sung `params/2.json#/$defs/retouch_layer_envelope` của SPEC-P02 và `sidecar/3.json#/$defs/retouch_layer` của SPEC-P13; validate ở biên retouch cho dữ liệu chuẩn hóa. UI R01 ghi lớp qua `ret_*`; dùng cơ chế patch N15 có sẵn của P02 ở nội bộ.
- `contracts/ipc-retouch-skin.md` — hợp đồng triển khai lệnh retouch v1, lỗi có sẵn và số đo cục bộ.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M01 (mask cọ, `lrs1`, dab), M03 (`FaceSet`, vùng má), M04 (A03/A04 `MaskRefine`, `MaskSet`, Reduced/Basic theo license gate), P02 (N15 nhận N14 và A04), P04 (`OklabWork`, Lab D50, ΔE00), P11 (pyramid/tile/halo), P13 (sidecar/history), F04 (IPC), F05 (tooltip), U04 (`dev_compare_set`). R06 và L04 tiêu thụ mặc định/số đo; R01 kiểm chứng qua mock ở biên khi các spec đó chưa triển khai.
- **Rủi ro nghiệm thu:** lỗ chân lông và nhiễu ISO cao cùng nằm trong P; kiểm bằng golden/BAP. Thiếu mẫu Monk có release chặn gate (BLK-002). Hằng số, Gaussian tháp/IIR, parity và ngân sách phải qua BAP/benchmark trên cấu hình đích. RISK-018 còn áp dụng cho việc rà soát mask M04; R01 dùng Gaussian chuẩn hóa (DEC-072).

## 9. Câu hỏi mở (đã chốt ở Gate S1/S2)
- [x] Q1 — TRS là tỉ lệ mean có trọng số của biên độ abs(P) sau/trước ở ROI má chuẩn W_f = 384 px (σ_P = 0,006·W_f). Dùng ngưỡng 1,00/0,75/0,55/0,40; G-01 dưới 0,9× ngưỡng, G-02 dưới 0,15 theo DEC-071/088. Level 0 là baseline identity; chỉ level 1–3 có yêu cầu trung bình +0,10.
- [x] Q2 — Đo độ giảm độ lệch chuẩn T+M để giữ khối C. Mức `dnb` 50 bao gồm mục tiêu 30 % của US-056; TRS ≥ 0,80 ở `texture` 90 theo FR-080.
- [x] Q3 — Đo thành phần màu trong Lab D50 bằng ΔE00 cùng L* ≤ 2, giữ kiểm tra |ΔH*ab| ≤ 1,0 và |ΔC*ab| ≤ 2,0. D&B đổi độ sáng có chủ đích; ràng buộc ΔL̄ và hue vẫn theo REQ-R01-21, DEC-072/073.
- [x] Q4 — Ghi `mode` + mức phần trăm nguyên 0–100 theo DEC-078/CHG-006, với ngoại lệ `fs_radius`, `radius`, `flow_pct` theo kiểu. P13 đã đổi thang số cũ; R01 đọc bí danh còn lại ở biên kiểu (plan §5), giữ schema version P02/P13.
- [x] Q5 — Dùng dữ liệu có release, bổ sung hai đầu thang Monk tới đủ bốn nhóm n ≥ 30 mặt/nhóm. Thiếu thì báo “không đủ dữ liệu” và gate chưa đạt; giữ DEC-031 và BLK-002.
- [x] Q6 — NFR-010 ghi rõ High-pass 24MP, ≤ 80 ms preview và ≤ 1,5 s render đầy đủ. Giữ mức CPU B+C ≤ 2,5 s ở §5 và đo ở T-R01-12.
- [x] Q7 — Giữ wire `light/natural/studio`, dùng lại key hiện có với nhãn Nhẹ/Vừa/Cao (ảnh viện) và Light/Medium/High (studio). T-R01-11 viết lại tooltip và guide theo thông số thật, giữ kết cấu tự nhiên theo Concept §5.3.
- [x] Q8 — R01 sở hữu FR-093 theo DEC-077; dùng khung O, `lrs1` và dab M01 đã merge. Một nét một bước History theo DEC-062.
- [x] Q9 — Hoãn FR-095 sau v1 theo DEC-077 và phạm vi do PO chốt.
- [x] Q10 — Trần 20/35/50 áp dụng mặc định và nguồn tự động. Slider chỉnh tay giữ 0–100, R06 cảnh báo theo BR-014 và DEC-085.
- [x] Q11 — Lấy level nguyên đã khai báo trong profile, không suy ra từ phần trăm; làm tròn rồi kẹp `default_smoothing_pct`. Graduation và aodai là level 1, prewedding level 2 theo DEC-089.
- [x] Q12 — Giữ các hệ số 0,85/0,75/0,9 và cổng ngoại lai 3–6σ̂, 2,5–5σ̂ làm hằng số tham chiếu v1. Dùng BAP/benchmark làm gate; nếu cần đổi hằng hoặc mặc định, mở CHG và review golden trước khi áp dụng.
