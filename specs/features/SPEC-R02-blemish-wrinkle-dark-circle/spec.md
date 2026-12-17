---
id: SPEC-R02
title: "Phát hiện khuyết điểm (heuristic đa thang L/a* + bộ phân loại tùy chọn) → đề xuất duyệt từng điểm → heal tự động giữ kết cấu (engine M06); giảm nếp nhăn (Hessian, giữ lại %); giảm quầng thâm (theo màu má của chính người đó); mặc định theo level 0–3, hook R06, công bằng Monk"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — dò đốm, màu) · QA (C — precision/recall, bias Monk, bộ nhãn) · Trend Curator + UX (C — mặc định level, BAP) · Legal (C — dữ liệu nhãn da, model phân loại)
refs:
  fr: [FR-085, FR-086, FR-089, FR-090, FR-091, FR-092, FR-073, FR-128, FR-129]
  us: [US-060, US-063, US-061, US-066]
  nfr: [NFR-004, NFR-011, NFR-012, NFR-018, NFR-034, NFR-039, NFR-045, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-010, BR-014, BR-015, BR-032]
  imp: [IMP-RET-005, IMP-RET-006, IMP-RET-004, IMP-AI-010, IMP-AI-008, IMP-RET-010]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-031, DEC-033, DEC-037, DEC-040, DEC-045]
  risk: [RISK-004, RISK-006, RISK-007, RISK-018]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-M06, SPEC-M03, SPEC-R01, SPEC-M02, SPEC-P02, SPEC-P13]
  consumers: [SPEC-R06, SPEC-L04, SPEC-U08]
---
# SPEC-R02 — Khuyết điểm, nếp nhăn, quầng thâm

> Thuật ngữ: Concept Clarity §2, §4.1 (trục B Tự nhiên, D Trung thực), §4.2 (cột **Blemish** theo level: 1 = mụn tạm thời; 2 = + thâm, đốm; 3 = + nếp nhăn nhẹ), §4.3 BAP. Hiến chương 4.2, 7.1, 7.3, 7.4, 8.3, 9, 10. Định nghĩa dùng chung (đơn vị `W_f`, Oklab/CIELAB, `NG_σ`, dải P/T/M/C, TRS, `SkinMetrics`, thứ tự lớp, giao thức Monk): **SPEC-R01 `contracts/skin-common.md`** — không định nghĩa lại. Quyết định: DEC-004 (mask Track A), DEC-031 (bias), DEC-033 (cache), DEC-040 (FTO — PatchMatch/Poisson/LaMa thuộc M06). Nguồn: `05_RETOUCH_ENGINE.md` §3, §4 (quầng thâm); `04_AI_SUBSYSTEM.md` (blemish detector tự train, LaMa); `03_CHINESE_TOOLS.md` §2 (祛斑祛痘, 去皱 có % giữ lại, 去黑眼圈); `09_BEAUTY_STANDARDS_CONTEXT.md` §4 (người lớn tuổi, sơ sinh, nam).
>
> **Clean-room:** dò blob đa thang theo Laplacian-of-Gaussian chuẩn hóa thang (Lindeberg 1998), độ tròn theo trị riêng Hessian, độ "đường" nếp nhăn theo Frangi et al. 1998, thống kê bền MAD — bài báo công khai. Retouch4me Heal, PixCake (祛痘/去皱/去黑眼圈), DR5 chỉ được mô tả bằng hành vi quan sát (duyệt điểm, % giữ nếp); không dùng mã/model/dữ liệu của chúng. Engine heal (patch/Poisson/LaMa) thuộc **SPEC-M06 (đề xuất)**; R02 chỉ ràng buộc vị trí nguồn và cách hòa kết cấu cho da.

## 1. Bối cảnh & mục tiêu
Dặm mụn là bước tốn thời gian nhất của retoucher ảnh viện (US-060). R02 tự **dò** mụn/đốm/thâm trên vùng da mặt, **đề xuất** từng điểm (có loại, điểm tin cậy) để người dùng duyệt, giữ nốt ruồi/tàn nhang/sẹo đặc trưng theo mặc định, rồi **heal** bằng engine M06 sao cho vùng sửa giữ kết cấu như da xung quanh. R02 cũng có **giảm nếp nhăn** với "giữ lại %" (FR-085) và **giảm quầng thâm** (FR-086) dựa trên màu má của chính người được chụp — không có mục tiêu màu tuyệt đối. Mặc định theo retouch level 0–3 (Concept §4.2) và Context Profile (người lớn tuổi, sơ sinh, nam: nhẹ hoặc tắt).

Người hưởng lợi: retoucher (giảm thời gian dặm), photographer cưới/kỷ yếu (1 click an toàn), người được chụp (đặc điểm nhận dạng — nốt ruồi, tàn nhang, nếp cười — được giữ).

## 2. Phạm vi
- **Trong phạm vi:**
  - Dò ứng viên khuyết điểm đa thang trên L và a* trong `face_skin` (trừ vùng bảo vệ), lọc theo tương phản tương đối, kích thước, độ tròn; phân loại heuristic `acne`, `dark_spot`, `mole`, `scar`, `freckle_field`; vùng tàn nhang/râu lún phún nhận diện theo mật độ và giữ mặc định.
  - Bộ phân loại nhỏ tùy chọn (int8, tự train — IMP-AI-010) chấm lại ứng viên khi model qua gate; không có model → heuristic.
  - Danh sách đề xuất, overlay, bật/tắt từng điểm, thêm điểm tay, "giữ nốt ruồi", "giữ tàn nhang" (FR-091, FR-092).
  - Heal tự động qua M06: chọn patch nguồn trong da của cùng mặt, hòa biên, tái chèn dải P để không "phẳng"; Amount mỗi lớp.
  - Giảm nếp nhăn (Hessian/Frangi trên dải T+M, trọng số vùng theo landmark, giữ lại %).
  - Giảm quầng thâm (mask `under_eye_*` của M04, tham chiếu màu má, kẹp ΔL, hồi chroma về da).
  - Mặc định level 0–3, ánh xạ `ret_apply_auto`, `ret_blemish_detect`, `ret_blemish_apply`; lưu sidecar; số đo cho R06.
  - Đánh giá precision/recall, giữ kết cấu, bias Monk, BAP.
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán heal/clone/remove (PatchMatch, Poisson, LaMa), cọ heal tay (SPEC-M06; FR-073 chỉ dùng chung engine).
  - Mask da/bộ phận (SPEC-M04), landmark (SPEC-M03), làm mịn (SPEC-R01), đỏ da/mạch máu lan tỏa và đều màu (SPEC-R03), mắt/răng (SPEC-R04), túi mắt (bọng) và nâng mí.
  - Huấn luyện bộ phân loại và thu dữ liệu (IMP-AI-010 — chỉ yêu cầu giao diện, gate, chỉ số ship); xóa hình xăm, xóa râu, trang điểm AI.
  - Hiển thị cảnh báo guardrail (SPEC-R06).
  - Chẩn đoán y khoa: loại "mụn/sẹo/đốm" là nhãn thẩm mỹ, không phải chẩn đoán da liễu.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R02-01 | Event | WHEN `ret_blemish_detect{sessionId, sensitivity, keepMoles, keepFreckles?, faceIds?}` được gọi, hệ thống SHALL dò ứng viên trên mỗi mặt có `face_skin` hợp lệ, trong miền `Ω = face_skin ≥ 0,5` trừ `protect` giãn 0,01·W_f, trừ `under_eye_*` (thuộc quầng thâm) và trừ `hair`, rồi trả `{proposals[]}` tất định (cùng đầu vào → cùng danh sách, cùng thứ tự). | FR-089, US-060 |
| REQ-R02-02 | Ubiquitous | Ứng viên SHALL được tìm bằng LoG chuẩn hóa thang (Lindeberg) trên hai kênh — `L` Oklab (cực trị tối) và `a*` CIELAB D50 (cực trị đỏ) — ở σ_k ∈ {0,003; 0,005; 0,008; 0,012; 0,018}·W_f, lấy cực trị cục bộ 3×3×3 (không gian × thang); bán kính `r = √2·σ_k`; tương phản tương đối `c = |Δ| / σ̂_loc` với Δ = chênh trung bình đĩa r so vành [1,5r; 2,5r] và σ̂_loc = 1,4826·MAD của dải P+T trong vành. | 05_RETOUCH §3, FR-089 |
| REQ-R02-03 | Ubiquitous | Ứng viên SHALL được giữ khi: `c ≥ τ(sens) = 3,2 − 2,0·sens/100` (sens 50 → 2,2); `0,004·W_f ≤ r ≤ 0,03·W_f`; độ tròn `λ_min/λ_max` (Hessian tại σ_k) ≥ 0,35; ≥ 90 % đĩa nằm trong Ω; trùng lặp (khoảng cách tâm < max(r_i, r_j)) gộp lấy c lớn nhất. | 05_RETOUCH §3 |
| REQ-R02-04 | Ubiquitous | Mỗi ứng viên SHALL có `kind` theo quy tắc heuristic (`contracts/blemish-rules.md`): `acne` (Δa* ≥ +2,5, ΔL* ≤ +1), `dark_spot` (ΔL* ≤ −3, \|Δa*\| < 2,5, Δb* ≥ −1), `mole` (ΔL* ≤ −8, độ tròn ≥ 0,7, biên sắc, r ≥ 0,006·W_f), `scar` (độ tròn < 0,5 hoặc ΔL* > +3 với vân khác vành), và `score` ∈ [0,1] = sigmoid(1,5·(c − τ)) × hệ số kind; ngưỡng tính trên chênh lệch so vành **của chính vùng đó** (không ngưỡng màu tuyệt đối). | FR-089, FR-092, Constitution 7.4 |
| REQ-R02-05 | Ubiquitous | Vùng có mật độ ứng viên tối nhỏ (r ≤ 0,008·W_f) > 8 điểm trong bán kính 0,05·W_f với phương sai màu thấp SHALL được gán `freckle_field` (tàn nhang/râu lún phún/lỗ chân lông đều) và các điểm trong đó SHALL có `keep_default = true` khi `keepFreckles` = true (mặc định). | FR-092, 09_BEAUTY §4 (nam, người lớn tuổi) |
| REQ-R02-06 | Optional | WHERE bộ phân loại blemish (int8, IMP-AI-010) đã qua `LicenseGate` (M02) và gate chất lượng/bias (REQ-R02-17), hệ thống SHALL chấm lại mỗi ứng viên trên patch 32×32 chuẩn hóa theo r, `score = 0,5·score_heuristic + 0,5·p_model`, `kind` = lớp model nếu p ≥ 0,6; nếu model vắng/lỗi, hệ thống SHALL dùng heuristic không báo lỗi chặn. | FR-089, IMP-AI-010, BR-032 |
| REQ-R02-07 | Ubiquitous | Đề xuất SHALL có `{id, faceId, x, y, r, kind, score, keep_default, selected}`; `x, y` chuẩn hóa analysis space, `r` theo đơn vị W_f; `id` = blake3(faceId ‖ x,y lượng tử 1e-4 ‖ kind) rút gọn — ổn định giữa các lần dò; `selected` mặc định = `score ≥ 0,5` ∧ ¬`keep_default` ∧ `kind` thuộc tập của level (§6.1). | FR-091, US-060 |
| REQ-R02-08 | Event | WHEN người dùng bật/tắt một điểm, thêm điểm tay (click → `kind: manual`, r theo cỡ cọ) hoặc bật "giữ nốt ruồi", hệ thống SHALL cập nhật lớp `blemish` trong một bước lịch sử và render lại chỉ vùng ảnh hưởng; tắt một điểm SHALL trả đúng pixel gốc tại điểm đó (ΔE00 max ≤ 0,1 so trước khi heal trong đĩa 1,5r). | FR-091, FR-092 |
| REQ-R02-09 | Event | WHEN `ret_blemish_apply{proposalIds|'all', engine}` được gọi, hệ thống SHALL heal mỗi điểm đã chọn qua engine heal của SPEC-M06 (đề xuất): đĩa đích bán kính `1,6·r`, `engine:'patch'` mặc định; `engine:'lama'` chỉ cho r > 0,02·W_f khi model LaMa khả dụng (khác → patch); nguồn patch SHALL thỏa REQ-R02-10; kết quả SHALL tái chèn kết cấu theo REQ-R02-11. | FR-090, US-060, IMP-RET-005 |
| REQ-R02-10 | Ubiquitous | Tâm nguồn patch SHALL nằm trên vành [2r; 6r] quanh điểm, đĩa nguồn 100 % trong `face_skin` ≥ 0,9 của **cùng mặt**, không chồng đĩa ứng viên khác, không cắt `protect`; chọn argmin `cost = SSD_Oklab(vành biên [1,0r; 1,5r]) + 4·|ΔB1| + 0,5·|Δ∇B1|` (B1 theo R01), hòa vỡ tie theo góc nhỏ nhất — tất định. | 05_RETOUCH §3 |
| REQ-R02-11 | Ubiquitous | Sau heal, dải P trong đĩa đích SHALL có năng lượng `E(P)` ∈ [0,7; 1,3] × năng lượng vành [1,6r; 2,6r]; nếu ngoài khoảng, hệ thống SHALL thay P đĩa đích bằng P của patch nguồn nhân hệ số khớp năng lượng (không thêm nhiễu ngẫu nhiên không seed). | 05_RETOUCH §3 "giữ kết cấu", Concept §4.1 B |
| REQ-R02-12 | Ubiquitous | Lớp `blemish` SHALL có `amount` ∈ [0,100] (mặc định 100) trộn `out = in + amount/100·(healed − in)` trong đĩa đích với biên feather 0,4r; mặc định mỗi level SHALL theo §6.1 (level 1: `acne`; level 2: + `dark_spot`; level 3: + `dark_spot`, `scar` = không tự chọn); `mole`, `scar`, `freckle_field` SHALL không bao giờ được tự chọn ở bất kỳ level nào. | Concept §4.2, BR-015, FR-092 |
| REQ-R02-13 | Ubiquitous | Lớp `wrinkle` SHALL tính bản đồ nếp `W ∈ [0,1]` = max theo σ_w ∈ {0,004; 0,007; 0,012}·W_f của độ "rãnh tối" Frangi trên `B0` (λ2 > 0, β = 0,5, c = 0,5·max‖H‖), nhân trọng số vùng (trán 1,0; đuôi mắt 1,0; dưới mắt 0,8; rãnh mũi–má 0,5; còn lại 0,3 — từ landmark), rồi `ΔL = r_w·W·max(0, R_w − B0)` với `R_w = NG_{0,02·W_f}(B0; s_f·(1 − W))`, `r_w = (amount/100)·(1 − keep/100)`, kẹp `r_w ≤ 0,9`; chỉ đổi L, không đụng dải P. | FR-085, US-063 |
| REQ-R02-14 | Ubiquitous | Lớp `dark_circle` SHALL dùng mask `under_eye_l/r` (M04) và tham chiếu má `(L_ref, a_ref, b_ref)` = trung vị `B1`, a, b trên `skin_sample_patches` má cùng bên (M03); với `d_L = max(0, L_ref − B1)`, hệ thống SHALL áp `ΔL = amt·0,8·d_L·α_ue` kẹp sao cho `B1 + ΔL ≤ L_ref + 0,01` và `ΔL ≤ 0,10`, và dời (a, b) dải thấp về `(a_ref, b_ref)` hệ số `amt·0,6·α_ue` (amt = amount/100); dải P SHALL không đổi. | FR-086, US-063, 05_RETOUCH §4 |
| REQ-R02-15 | Event | WHEN `ret_apply_auto{level}` được gọi, hệ thống SHALL chạy dò (sens 50, keepMoles, keepFreckles) và tạo lớp R02 theo §6.1 (level 0–1 không `wrinkle`/`dark_circle`; level 2 `dark_circle` 30; level 3 `wrinkle` 50/keep 40 + `dark_circle` 50); Context Profile `elderly`, `newborn`, `mens` (alias `male` → `mens`, DEC-097), `corporate` SHALL hạ mặc định theo §6.1. | Concept §4.2, BR-008, FR-128, 09_BEAUTY §4 |
| REQ-R02-16 | Ubiquitous | Hiệu năng ngưỡng phát hiện SHALL đạt trên bộ nhãn ≥ 100 ảnh (plan §4): heuristic **ship floor** recall ≥ 0,75 và precision ≥ 0,80 (khớp khi khoảng cách tâm ≤ max(r_gt, 0,005·W_f)); có bộ phân loại: recall ≥ 0,85 và precision ≥ 0,80 (FR-089); tỉ lệ nốt ruồi có nhãn bị tự chọn SHALL ≤ 2 %. | FR-089, IMP-AI-010 |
| REQ-R02-17 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (`skin-common.md` §7): chênh recall và precision giữa nhóm ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu); chênh tỉ lệ tự chọn nhầm nốt ruồi/tàn nhang ≤ 2 điểm %; chênh mức giảm ΔE00 dưới mắt–má (quầng thâm) ≤ 5 điểm %; vượt gate → tắt tự chọn (chỉ đề xuất) cho cấu hình đó. | DEC-031, Constitution 7.4 |
| REQ-R02-18 | Ubiquitous | Ở mặc định mọi level, sau lớp R02 TRS má SHALL ≥ 0,95 (R02 không làm phẳng da) và vùng heal SHALL không lộ: ΔE00 trung bình vành biên [1,4r; 1,8r] giữa trước/sau ≤ 1,5 và không viền sáng/tối (|ΔL| profile qua biên ≤ 0,02). | Concept §4.1–4.2, FR-090 |
| REQ-R02-19 | State | WHILE mask `face_skin` hoặc `under_eye` của mặt `low_confidence`, hoặc mặt có cờ `profile`/`occluded_partial` (M03), hệ thống SHALL vẫn cho dò khi gọi trực tiếp nhưng `ret_apply_auto` SHALL không tự chọn/áp lớp R02 cho mặt đó và trả lý do. | REQ-M04-08, REQ-M03-07 |
| REQ-R02-20 | Unwanted | IF ảnh không có mặt có landmark THEN `ret_blemish_detect` SHALL trả `E_NO_FACE`; IF `face_w` gốc < 96 px THEN mặt đó SHALL bị bỏ qua (`face_too_small`) vì r_min < 0,4 px. | REQ-M04-17 |
| REQ-R02-21 | Ubiquitous | Hệ thống SHALL đạt thời gian: dò 1 mặt (24MP) ≤ 400 ms Tier B GPU / ≤ 1,2 s CPU (không model); heal 50 điểm patch ≤ 300 ms preview; bật/tắt 1 điểm → frame ≤ 33 ms Tier B; wrinkle/dark_circle phần preview ≤ 6 ms Tier B. | 05_RETOUCH §8, NFR-004 |
| REQ-R02-22 | Ubiquitous | Lớp `blemish`, `wrinkle`, `dark_circle` SHALL lưu theo `contracts/blemish.schema.json` trong `retouch.layers[]` (toạ độ chuẩn hóa, không pixel, `face_ref`), theo thứ tự `skin-common.md` §6; danh sách đề xuất chưa duyệt SHALL không lưu sidecar (chỉ điểm đã chọn hoặc đã bỏ chọn thủ công). | REQ-P13-03, DEC-033 |
| REQ-R02-23 | Event | WHEN lớp R02 đổi, hệ thống SHALL điền `SkinMetrics.{blemish_healed, heal_area_pct, wrinkle_factor, dark_circle_dl}` (R01 `skin-common.md` §5) cho R06; R02 SHALL không tự hiển thị cảnh báo. | FR-129, IMP-RET-010 |
| REQ-R02-24 | Ubiquitous | Mọi control R02 SHALL có key i18n 4 trường dưới `retouch.skin.*`/`retouch.heal.*` (DEC-007), tooltip ngắn ≤ 80 ký tự, overlay đề xuất không chỉ dựa màu (hình dạng theo kind), điều hướng điểm bằng bàn phím (Tab/Space bật tắt). | Constitution 5, 6, 11, NFR-051, NFR-054 |
| REQ-R02-25 | Ubiquitous | Toạ độ đề xuất, patch, thống kê màu SHALL chỉ ở cục bộ; log không chứa toạ độ/đường dẫn đầy đủ; không mạng. Dữ liệu huấn luyện bộ phân loại SHALL chỉ từ ảnh có release cho phép huấn luyện AI. | Constitution 1.3–1.4, NFR-046, RISK-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R02-01** (REQ-R02-01, REQ-R02-02, REQ-R02-03)
  - Given SYN-BLEM (da tổng hợp SYN-SKIN của R01 + 40 đốm Gauss biết vị trí/r/tương phản, 10 đốm trên vùng `protect`), When dò sens 50 hai lần (CPU và GPU), Then mọi đốm r ∈ [0,004; 0,03]·W_f và c ≥ 2,6 được tìm (recall 100 %), 0 đề xuất trong vùng bảo vệ/tóc/dưới mắt, danh sách CPU = GPU = lần 2 (cùng id, thứ tự).
  - Kiểm chứng: TC-UNIT-BLM-001, TC-UNIT-BLM-002
- **AC-R02-02** (REQ-R02-04, REQ-R02-05)
  - Given SYN-BLEM có đốm đỏ, đốm nâu, nốt ruồi tròn tối, vệt dài, cụm 30 chấm nhỏ đều, When dò, Then kind đúng ≥ 95 % đốm tổng hợp; cụm chấm → `freckle_field`, `keep_default = true`; đổi độ sáng toàn ảnh ×0,5 và ×2 (pha da khác nhau) → cùng kind (ngưỡng tương đối).
  - Kiểm chứng: TC-UNIT-BLM-003
- **AC-R02-03** (REQ-R02-06)
  - Given model mock qua gate và model vắng, When dò, Then có model: score = 0,5·h + 0,5·p, kind theo model khi p ≥ 0,6; vắng: kết quả = heuristic, không lỗi chặn, trạng thái `classifier: unavailable`.
  - Kiểm chứng: TC-INT-BLM-001
- **AC-R02-04** (REQ-R02-07, REQ-R02-08, REQ-R02-22)
  - Given 1 ảnh có 25 đề xuất, When bỏ chọn 3 điểm, thêm 1 điểm tay, lưu, mở lại và dò lại, Then id ổn định, sidecar chỉ chứa điểm chọn/bỏ chọn thủ công (không danh sách thô), điểm bỏ chọn trả pixel gốc (ΔE00 max ≤ 0,1 trong 1,5r), mỗi thao tác 1 bước lịch sử.
  - Kiểm chứng: TC-INT-BLM-002, TC-E2E-BLM-001
- **AC-R02-05** (REQ-R02-09, REQ-R02-10, REQ-R02-11, REQ-R02-18)
  - Given bộ G3 + SYN-BLEM, When heal tất cả điểm đã chọn (patch), Then nguồn patch nằm trong da cùng mặt, ngoài protect; E(P) đĩa đích / vành ∈ [0,7; 1,3]; ΔE00 vành biên ≤ 1,5; |ΔL| qua biên ≤ 0,02; TRS má ≥ 0,95; điểm r > 0,02·W_f với `lama` khi có model → dùng LaMa, khi không → patch.
  - Kiểm chứng: TC-GOLD-BLM-001, TC-UNIT-BLM-004
- **AC-R02-06** (REQ-R02-12, REQ-R02-15)
  - Given BAP set, When `ret_apply_auto` level 1/2/3 và Context Profile `elderly`, `newborn`, `mens`, Then tập kind tự chọn đúng §6.1, `mole`/`scar`/`freckle_field` không bao giờ tự chọn; `wrinkle`/`dark_circle` có đúng tham số; `amount` 50 cho kết quả trung điểm (ΔE00 ≤ 0,5 so nội suy tuyến tính).
  - Kiểm chứng: TC-INT-BLM-003, TC-GOLD-BLM-002
- **AC-R02-07** (REQ-R02-13)
  - Given SYN-WRINKLE (rãnh tối hình sin dài, độ sâu biết trước, trên nền kết cấu P), When `wrinkle` amount 100 keep 0 / 50 / 100, Then độ sâu rãnh giảm 85–90 % / 43–47 % / 0 %; năng lượng P thay đổi ≤ 2 %; đốm tròn (không phải rãnh) không bị ảnh hưởng (> 90 % biên độ còn lại); nếp vùng rãnh mũi–má giảm ≤ 50 % mức trán ở cùng tham số.
  - Kiểm chứng: TC-UNIT-SKIN-040, TC-GOLD-SKIN-040
- **AC-R02-08** (REQ-R02-14)
  - Given G3 (mặt có quầng), When `dark_circle` 0/50/100, Then ΔE00 trung bình dưới mắt–má giảm ≥ 25 % (50) và ≥ 40 % (100); không pixel nào L sau > L_ref + 0,01 (không vệt trắng); C*ab dưới mắt sau ≥ 0,8 × C*ab má (không xám); năng lượng P vùng dưới mắt đổi ≤ 3 %.
  - Kiểm chứng: TC-GOLD-SKIN-041, TC-UNIT-SKIN-041
- **AC-R02-09** (REQ-R02-16)
  - Given bộ nhãn khuyết điểm ≥ 100 ảnh (plan §4, ≥ 2 người gán, bất đồng giải bằng người thứ ba), When dò sens 50 heuristic và (nếu có) có bộ phân loại, Then heuristic recall ≥ 0,75, precision ≥ 0,80; có phân loại recall ≥ 0,85, precision ≥ 0,80; nốt ruồi có nhãn bị tự chọn ≤ 2 %.
  - Kiểm chứng: TC-GOLD-BLM-003
- **AC-R02-10** (REQ-R02-17)
  - Given bộ nhãn phân nhóm Monk (n ≥ 30 mặt/nhóm hoặc "không đủ dữ liệu"), When đo, Then chênh recall/precision ≤ 5 điểm %, chênh tự chọn nhầm nốt ruồi/tàn nhang ≤ 2 điểm %, chênh mức giảm quầng thâm ≤ 5 điểm %; báo cáo CI95.
  - Kiểm chứng: TC-GOLD-BLM-004
- **AC-R02-11** (REQ-R02-19, REQ-R02-20)
  - Given mặt bị che (low_confidence), mặt nghiêng `profile`, mặt 80 px và ảnh phong cảnh, When `ret_apply_auto{level:2}` và `ret_blemish_detect`, Then không lớp tự động cho mặt che/nghiêng/nhỏ (lý do đúng); dò trực tiếp mặt che vẫn trả đề xuất; ảnh phong cảnh → `E_NO_FACE`.
  - Kiểm chứng: TC-INT-BLM-004
- **AC-R02-12** (REQ-R02-21)
  - Given 24MP 1 mặt và 45MP 6 mặt, Tier A/B/C và CPU, When dò, áp 50 điểm, bật/tắt điểm, kéo wrinkle/dark_circle, Then đạt bảng §5.
  - Kiểm chứng: TC-PERF-BLM-001, TC-PERF-BLM-002
- **AC-R02-13** (REQ-R02-23)
  - Given R06 mock, When thêm/bỏ điểm và đổi wrinkle/dark_circle, Then `SkinMetrics` có `blemish_healed`, `heal_area_pct` (diện tích heal/diện tích face_skin), `wrinkle_factor` = r_w, `dark_circle_dl` = ΔL trung bình; không cảnh báo UI riêng từ R02.
  - Kiểm chứng: TC-INT-BLM-005
- **AC-R02-14** (REQ-R02-24)
  - Given locale vi/en và trình đọc NVDA, When duyệt đề xuất bằng Tab/Space, Then mỗi điểm đọc được "loại, điểm tin cậy, đã chọn/chưa"; overlay dùng hình (tròn đặc = chọn, tròn rỗng = bỏ, tam giác = giữ) ngoài màu; key đủ 4 trường, ≤ 80 ký tự.
  - Kiểm chứng: TC-E2E-BLM-002
- **AC-R02-15** (REQ-R02-25)
  - Given proxy đếm mạng và log `trace`, When dò/heal 20 ảnh, Then 0 byte mạng, log không có toạ độ/đường dẫn đầy đủ; manifest dữ liệu huấn luyện (nếu có model) có cờ release "huấn luyện AI".
  - Kiểm chứng: TC-INT-BLM-006

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau đo (Q5). 24MP, 1 mặt `face_w` ≈ 1500 px, p95.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Dò (LoG 5 thang × 2 kênh + lọc + kind), mỗi mặt | ≤ 150 ms | ≤ 400 ms | ≤ 1,0 s | ≤ 1,2 s | TC-PERF-BLM-001 |
| Bộ phân loại (≤ 200 ứng viên, int8 CPU) | +40 ms | +60 ms | +150 ms | +60 ms | TC-PERF-BLM-001 |
| Heal 50 điểm patch (preview) | ≤ 120 ms | ≤ 300 ms | ≤ 800 ms | ≤ 900 ms | TC-PERF-BLM-002 |
| Bật/tắt 1 điểm → frame | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-BLM-002 |
| wrinkle + dark_circle, phần preview | ≤ 2 ms | ≤ 6 ms | ≤ 15 ms | ≤ 40 ms | TC-PERF-BLM-002 |
| Export 24MP (50 điểm + wrinkle + dark_circle) | ≤ 0,5 s | ≤ 1,2 s | ≤ 3 s | ≤ 3 s | TC-PERF-BLM-002 |
- Dò chạy nền (worker), không chặn frame (Constitution 3.4); hủy được. **VRAM:** ≤ 64 MB thêm (tháp LoG theo ROI mặt). **Model** phân loại ≤ 6 MB int8 (04_AI §Bundled).
- **Chất lượng:** recall/precision §3 REQ-R02-16; giữ kết cấu REQ-R02-18; golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99 (bảng "Skin smooth / retouch"); bias Monk ≤ 5 điểm % (gate).

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định theo level & Context Profile
| Level | Kind tự chọn (`blemish`) | `wrinkle` amount/keep | `dark_circle` amount |
|---|---|---|---|
| 0 | (không dò) | — | — |
| 1 | `acne` | — | — |
| 2 | `acne`, `dark_spot` | — | 30 |
| 3 | `acne`, `dark_spot` | 50 / 40 (r_w = 0,30) | 50 |
| Hạ theo ngữ cảnh | `newborn`: không lớp R02 (da sơ sinh có đỏ/đốm tự nhiên — 09_BEAUTY #11) · `elderly`: không `wrinkle`, `dark_circle` ≤ 20 · `mens` (alias `male`, DEC-097): chỉ `acne` · `corporate`: chỉ `acne`, không `wrinkle` | | |
- `mole`, `scar`, `freckle_field`, `manual` không bao giờ tự chọn. `sensitivity` mặc định 50 (tooltip 40–60). Slider `wrinkle.keep` 0–100 (FR-085 "giữ lại %"), `amount` 0–100.
### 6.2 i18n & tooltip
- **Key có sẵn:** `retouch.heal.auto_detect`, `retouch.skin.acne`, `retouch.skin.conceal`, `retouch.skin.wrinkle`, `retouch.skin.dark_circle`.
- **Key mới:** `retouch.heal.sensitivity`, `retouch.heal.keep_moles`, `retouch.heal.keep_freckles`, `retouch.heal.add_point`, `retouch.heal.select_all`, `retouch.heal.kind_acne`, `retouch.heal.kind_dark_spot`, `retouch.heal.kind_mole`, `retouch.heal.kind_scar`, `retouch.heal.kind_freckle`, `retouch.heal.kind_manual`, `retouch.heal.blemish_amount`, `retouch.skin.wrinkle_keep`, `retouch.skin.dark_circle_amount`; thông báo `retouch.heal.info_classifier_unavailable`, `retouch.heal.info_no_face`.
- **Tooltip mẫu:** `retouch.heal.keep_moles.tooltip_short` = "Không tự xóa nốt ruồi — đặc điểm nhận dạng của người được chụp." (≤ 80).
- **Sổ hướng dẫn:** `06-retouch-da#xoa-khuyet-diem` (duyệt điểm, phím), `#giu-not-ruoi`, `#nep-nhan`, `#quang-tham`.
### 6.3 Rào chắn thẩm mỹ & A11y
- Giữ đặc điểm nhận dạng (nốt ruồi, tàn nhang, sẹo) mặc định (Concept §4.1 D, Constitution 7.4); người dùng chủ động chọn mới sửa. Nếp nhăn không xóa hết ở mặc định (r_w ≤ 0,30), trần 0,9. Quầng thâm không sáng hơn má.
- Văn bản: gọi là "khuyết điểm tạm thời/vết thâm", tránh ngôn từ chê bai; không gắn tông da với đẹp/xấu.
- A11y: REQ-R02-24.

## 7. Dữ liệu & hợp đồng
- `contracts/blemish-rules.md` — bảng quy tắc kind, thang σ, ngưỡng, mật độ freckle, định nghĩa khớp precision/recall, giao thức gán nhãn.
- `contracts/blemish_types.rs` — `BlemishProposal`, `BlemishKind`, `BlemishLayerParams`, `WrinkleParams`, `DarkCircleParams`, trait `BlemishDetector`, `BlemishClassifier`, `SkinHealPort` (cổng tới engine M06).
- `contracts/blemish.schema.json` — lớp `blemish`, `wrinkle`, `dark_circle`.
- IPC: `ret_blemish_detect`, `ret_blemish_apply` (đã có trong 05_API_CONTRACTS — mở rộng `keepFreckles`, `faceIds`, kết quả `classifier`), `ret_set_overlay{overlay:'blemish_proposals'}` (đề xuất; SPEC-R01 `contracts/ipc-retouch-skin.md`).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** SPEC-M06 (đề xuất) — engine heal patch/Poisson/LaMa và trait gọi theo đĩa; M04 (`face_skin`, `protect`, `under_eye_*`, `low_confidence`); M03 (landmark vùng trán/đuôi mắt/rãnh mũi–má, `skin_sample_patches`); R01 (`skin-common.md`, B0/B1, TRS, `SkinMetrics`); M02 (gate model phân loại, LaMa); IMP-AI-010 (dữ liệu + huấn luyện phân loại); BLK-002 (ảnh nhãn có release).
- **Rủi ro:** (1) heuristic không đạt FR-089 (recall 0,85) → ship floor 0,75 + duyệt tay (Q1); (2) da ngăm: tương phản đỏ thấp hơn → recall a* giảm — bù bằng ngưỡng tương đối σ̂_loc, đo bằng gate; (3) râu lún phún/tàn nhang bị nhận nhầm → `freckle_field`; (4) trang điểm che khuyết điểm → ít ứng viên (đúng); (5) PatchMatch/Poisson FTO (RISK-018) thuộc M06; (6) dữ liệu nhãn da là dữ liệu sinh trắc nhạy cảm (Luật 91/2025) — chỉ cục bộ, release có tick huấn luyện.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Ngưỡng phát hiện mâu thuẫn:** FR-089 recall ≥ 85 %, precision ≥ 80 %; IMP-AI-010 precision ≥ 0,85, recall ≥ 0,75; 05_RETOUCH có bộ phân loại bắt buộc. Spec: heuristic ship floor R ≥ 0,75 / P ≥ 0,80 (luôn có duyệt tay), FR-089 áp khi có phân loại. Cần PO chấp nhận hoặc CHG FR-089 (DEC đề xuất R-7). — PO + QA — S5
- [ ] Q2 — SPEC-M06 chưa có REQ: cần cổng `heal_disk(center, r_target, source_center, engine)` tất định, trả kết quả cho tile + halo; LaMa ROI 512² tối thiểu cho r > 0,02·W_f. Phối hợp với người viết M06. — Tech Lead — S4
- [ ] Q3 — Bộ nhãn khuyết điểm ≥ 100 ảnh (FR-089) + phân nhóm Monk 4 nhóm: nguồn, giấy phép (release có huấn luyện AI nếu dùng cho model), chi phí gán (~10 phút/ảnh). Dùng chung BAP? — QA + PM + Legal — S4
- [ ] Q4 — Mặc định "giữ tàn nhang" = bật — Trend Curator xác nhận theo thị trường VN/CN (tàn nhang thường bị xóa trong ảnh viện CN). — Trend Curator + PO — S5
- [ ] Q5 — Ngân sách §5 đề xuất; 05_RETOUCH ghi "blemish detect ≤ 400 ms (dGPU)" không nói số mặt — spec hiểu là mỗi mặt. — Tech Lead + QA — S5
- [ ] Q6 — FR-085 (Could) và FR-086 (Should) cùng chung US-063 với R03; ranh giới: quầng thâm thuộc R02 (spec map), đỏ da lan tỏa thuộc R03. Mạch máu mắt (lòng trắng) thuộc R04. Xác nhận. — PO — S5
- [ ] Q7 — Context Profile `elderly`/`mens`/`corporate`/`newborn` (alias `male` → `mens`, DEC-097) chưa có id chính thức trong `context_profiles.json` (L04). Đặt id chuẩn. — Trend Curator + L04 owner — S6
- [ ] Q8 — Lưu đề xuất bị **bỏ chọn tự động** (không phải người dùng) vào sidecar không? Spec: không (tái tạo khi dò lại, id ổn định); cần CHG-002/P13 cho kiểu lớp mới. — Tech Lead — S5
- [ ] Q9 — Hệ số heuristic (Δa* +2,5, ΔL* −3/−8, mật độ 8/0,05·W_f, Frangi β/c, 0,8/0,6 quầng) là `[ƯỚC LƯỢNG]` — hiệu chỉnh trên bộ nhãn và BAP. — Imaging + QA — S6
