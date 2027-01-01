---
id: SPEC-R02
title: "Dò và duyệt khuyết điểm, heal giữ kết cấu và giảm quầng thâm theo màu má"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — dò đốm, màu) · QA (C — precision/recall, bias Monk, bộ nhãn) · Trend Curator + UX (C — mặc định level, BAP) · Legal (C — quyền dùng ảnh và FTO của engine heal)
refs:
  fr: [FR-085, FR-086, FR-089, FR-090, FR-091, FR-092, FR-073, FR-128, FR-129]
  us: [US-060, US-063, US-061, US-066]
  nfr: [NFR-004, NFR-011, NFR-012, NFR-018, NFR-034, NFR-039, NFR-045, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-010, BR-014, BR-015, BR-032]
  imp: [IMP-RET-005, IMP-RET-006, IMP-RET-004, IMP-AI-010, IMP-AI-008, IMP-RET-010]
  adr: []
  dec: [DEC-007, DEC-010, DEC-012, DEC-030, DEC-031, DEC-033, DEC-040, DEC-045, DEC-063, DEC-064, DEC-072, DEC-073, DEC-074, DEC-075, DEC-078, DEC-085, DEC-095, DEC-097, DEC-151, DEC-154, DEC-160]
  risk: [RISK-004, RISK-006, RISK-007, RISK-018]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-M06, SPEC-M03, SPEC-R01, SPEC-F04, SPEC-P02, SPEC-P13]
  consumers: [SPEC-R06, SPEC-L04, SPEC-U08]
---
# SPEC-R02 — Khuyết điểm, nếp nhăn, quầng thâm

> Thuật ngữ: Concept Clarity §2, §4.1 (trục B Tự nhiên, D Trung thực), §4.2 (cột **Blemish** theo level: 1 = mụn tạm thời; 2 = + thâm, đốm; 3 = + nếp nhăn nhẹ), §4.3 BAP. Hiến chương 4.2, 7.1, 7.3, 7.4, 8.3, 9, 10. Định nghĩa dùng chung (đơn vị `W_f`, Oklab/CIELAB, `NG_σ`, dải P/T/M/C, TRS, `SkinMetrics`, thứ tự lớp, giao thức Monk): **SPEC-R01 `contracts/skin-common.md`** — không định nghĩa lại. Áp dụng mask Reduced của M04, gate Monk DEC-031, cache DEC-033 và FTO DEC-040/067. Nguồn: `05_RETOUCH_ENGINE.md` §3, §4 (quầng thâm); `04_AI_SUBSYSTEM.md` (blemish detector tự train, LaMa); `03_CHINESE_TOOLS.md` §2 (祛斑祛痘, 去皱 có % giữ lại, 去黑眼圈); `09_BEAUTY_STANDARDS_CONTEXT.md` §4 (người lớn tuổi, sơ sinh, nam).
>
> **Clean-room:** dò blob đa thang theo Laplacian-of-Gaussian chuẩn hóa thang (Lindeberg 1998), độ tròn theo trị riêng Hessian, độ "đường" nếp nhăn theo Frangi et al. 1998, thống kê bền MAD — bài báo công khai. Retouch4me Heal, PixCake (祛痘/去皱/去黑眼圈), DR5 chỉ được mô tả bằng hành vi quan sát (duyệt điểm, % giữ nếp); không dùng mã/model/dữ liệu của chúng. R02 dùng cổng patch cổ điển của **SPEC-M06**; R02 ràng buộc vị trí nguồn và cách hòa kết cấu cho da.

## 1. Bối cảnh & mục tiêu
Dặm mụn là bước tốn thời gian nhất của retoucher ảnh viện (US-060). R02 tự **dò** mụn/đốm/thâm trên vùng da mặt, **đề xuất** từng điểm (có loại, điểm tin cậy) để người dùng duyệt, giữ nốt ruồi/tàn nhang/sẹo đặc trưng theo mặc định, rồi **heal** bằng engine M06 sao cho vùng sửa giữ kết cấu như da xung quanh. R02 cũng có **giảm quầng thâm** (FR-086) dựa trên màu má của chính người được chụp — không có mục tiêu màu tuyệt đối. Mặc định theo retouch level 0–3 và Context Profile. Giảm nếp nhăn (FR-085, Could) hoãn sau v1.

Người hưởng lợi: retoucher (giảm thời gian dặm), photographer cưới/kỷ yếu (1 click an toàn), người được chụp (đặc điểm nhận dạng — nốt ruồi, tàn nhang, nếp cười — được giữ).

## 2. Phạm vi
- **Trong phạm vi:**
  - Dò ứng viên khuyết điểm đa thang trên L và a* trong `face_skin` (trừ vùng bảo vệ), lọc theo tương phản tương đối, kích thước, độ tròn; phân loại heuristic `acne`, `dark_spot`, `mole`, `scar`, `freckle_field`; vùng tàn nhang/râu lún phún nhận diện theo mật độ và giữ mặc định.
  - Danh sách đề xuất, overlay, bật/tắt từng điểm, đánh dấu điểm cần giữ, bảo vệ nốt ruồi/tàn nhang mặc định (FR-091, FR-092).
  - Heal tự động qua M06: chọn patch nguồn trong da của cùng mặt, hòa biên, tái chèn dải P để không "phẳng"; Amount mỗi lớp.
  - Giảm quầng thâm (mask `under_eye_*` của M04, tham chiếu màu má, kẹp ΔL, hồi chroma về da).
  - Mặc định level 0–3, ánh xạ `ret_apply_auto`, `ret_blemish_detect`, `ret_blemish_apply`; lưu sidecar; số đo cho R06.
  - Đánh giá precision/recall, giữ kết cấu, bias Monk, BAP.
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán heal/clone/remove (PatchMatch, Poisson, LaMa), cọ heal tay (SPEC-M06; FR-073 chỉ dùng chung engine).
  - Mask da/bộ phận (SPEC-M04), landmark (SPEC-M03), làm mịn (SPEC-R01), đỏ da/mạch máu lan tỏa và đều màu (SPEC-R03), mắt/răng (SPEC-R04), túi mắt (bọng) và nâng mí.
  - **Hoãn sau v1:** giảm nếp nhăn (FR-085), classifier và huấn luyện (IMP-AI-010), LaMa cho khuyết điểm, thêm điểm/cọ riêng R02, tự dò lại khi kéo slider Develop. Cọ sửa thủ công dùng công cụ M06.
  - Xóa hình xăm, xóa râu, trang điểm AI.
  - Hiển thị cảnh báo guardrail (SPEC-R06).
  - Chẩn đoán y khoa: loại "mụn/sẹo/đốm" là nhãn thẩm mỹ, không phải chẩn đoán da liễu.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R02-01 | Event | WHEN gọi `ret_blemish_detect`, hệ thống SHALL dò mỗi mặt được yêu cầu theo hợp đồng IPC, trong miền `Ω = face_skin ≥ 0,5` của mặt đó trừ `protect` giãn 0,01·W_f, `under_eye_l/r` và plane `hair` khi có. M04 Reduced là đường v1; `protect` và owner của mặt vẫn bắt buộc. Thứ tự và ID của danh sách tất định. | FR-089, US-060 |
| REQ-R02-02 | Ubiquitous | Ứng viên SHALL được tìm bằng LoG chuẩn hóa thang trên L Oklab (cực trị tối) và a* CIELAB D50 (cực trị đỏ) ở σ_k ∈ {0,003; 0,005; 0,008; 0,012; 0,018}·W_f. Cực trị cục bộ 3×3×3, r = √2·σ_k và tương phản đĩa/vành chuẩn hóa MAD theo `blemish-rules.md` §2. | 05_RETOUCH §3, FR-089 |
| REQ-R02-03 | Ubiquitous | Ứng viên SHALL được giữ khi: `c ≥ τ(sens) = 3,2 − 2,0·sens/100` (sens 50 → 2,2); `0,004·W_f ≤ r ≤ 0,03·W_f`; độ tròn `λ_min/λ_max` (Hessian tại σ_k) ≥ 0,35; ≥ 90 % đĩa nằm trong Ω; trùng lặp (khoảng cách tâm < max(r_i, r_j)) gộp lấy c lớn nhất. | 05_RETOUCH §3 |
| REQ-R02-04 | Ubiquitous | Mỗi ứng viên SHALL có `kind` theo quy tắc heuristic (`contracts/blemish-rules.md`): `acne` (Δa* ≥ +2,5, ΔL* ≤ +1), `dark_spot` (ΔL* ≤ −3, \|Δa*\| < 2,5, Δb* ≥ −1), `mole` (ΔL* ≤ −8, độ tròn ≥ 0,7, biên sắc, r ≥ 0,006·W_f), `scar` (độ tròn < 0,5 hoặc ΔL* > +3 với vân khác vành), và `score` ∈ [0,1] = sigmoid(1,5·(c − τ)) × hệ số kind; ngưỡng tính trên chênh lệch so vành **của chính vùng đó** (không ngưỡng màu tuyệt đối). | FR-089, FR-092, Constitution 7.4 |
| REQ-R02-05 | Ubiquitous | Vùng có mật độ ứng viên tối nhỏ (r ≤ 0,008·W_f) > 8 điểm trong bán kính 0,05·W_f với phương sai màu thấp SHALL được gán `freckle_field` (tàn nhang/râu lún phún/lỗ chân lông đều) và các điểm trong đó SHALL có `keep_default = true` khi `keepFreckles` = true (mặc định). | FR-092, 09_BEAUTY §4 (nam, người lớn tuổi) |
| REQ-R02-06 | Optional | **Hoãn sau v1.** WHERE classifier IMP-AI-010 qua LicenseGate M02 và gate chất lượng/bias, hệ thống SHALL chấm lại ứng viên trên patch 32×32, dùng score 0,5·score_heuristic + 0,5·p_model và lấy kind của model khi p ≥ 0,6. Khi model vắng/lỗi, dùng heuristic. | FR-089, IMP-AI-010, BR-032 |
| REQ-R02-07 | Ubiquitous | Đề xuất IPC SHALL có `{id, faceId, x, y, r, kind, score, keepDefault, selected}`. x/y chuẩn hóa trong khung O của M03/P10; r tính theo W_f. ID theo `blemish-rules.md` §2. Gợi ý chọn theo score ≥ 0,5, không có cờ giữ, kind thuộc mức mặc định và gate công bằng đạt; điểm đã lưu ghi đè gợi ý trùng (cùng ID hoặc trùng đĩa theo §2). | FR-091, US-060 |
| REQ-R02-08 | Event | WHEN người dùng thay đổi lựa chọn, hệ thống SHALL cập nhật overlay ngay. Khi xác nhận Áp dụng hoặc bỏ một điểm đã áp, hệ thống SHALL ghi một bước History P13, render lại vùng ảnh hưởng. So với cùng chồng lớp có điểm đó bị tắt, sai khác ΔE00 max ≤ 0,1 trong đĩa 1,5r. | FR-091, FR-092 |
| REQ-R02-09 | Event | WHEN gọi `ret_blemish_apply`, hệ thống SHALL dùng API thuần `HealEngine::heal` của M06 (REQ-M06-18, T-M06-08) cho điểm đã xác nhận. Dùng ROI và offset của đĩa nguồn/đích, đích bán kính 1,6·r, kết quả cắt về tile với halo theo hợp đồng. Chỉ patch cổ điển ở v1. Thiếu nguồn hợp lệ thì bỏ điểm và giữ nguyên pixel của điểm đó; khi không áp được điểm nào giữ nguyên phiên bản. | FR-090, US-060, IMP-RET-005 |
| REQ-R02-10 | Ubiquitous | Tâm nguồn patch SHALL nằm trên vành [2r; 6r] quanh điểm, đĩa nguồn 100 % trong `face_skin` ≥ 0,9 của **cùng mặt**, không chồng đĩa ứng viên khác, không cắt `protect`; chọn argmin `cost = SSD_Oklab(vành biên [1,0r; 1,5r]) + 4·|ΔB1| + 0,5·|Δ∇B1|` (B1 theo R01), hòa vỡ tie theo góc nhỏ nhất — tất định. Nguồn đã chọn SHALL được lưu cùng điểm và dùng lại cho preview, export và lần mở sau. | 05_RETOUCH §3 |
| REQ-R02-11 | Ubiquitous | Sau heal, dải P trong đĩa đích SHALL có năng lượng `E(P)` ∈ [0,7; 1,3] × năng lượng vành [1,6r; 2,6r]; nếu ngoài khoảng, hệ thống SHALL thay P đĩa đích bằng P của patch nguồn nhân hệ số khớp năng lượng (không thêm nhiễu ngẫu nhiên không seed). | 05_RETOUCH §3 "giữ kết cấu", Concept §4.1 B |
| REQ-R02-12 | Ubiquitous | Lớp `blemish` SHALL trộn `out = in + amount/100·(healed − in)` với amount nguyên 0–100 (lớp mới mặc định 100), opacity của lớp và biên feather 0,4r. Tự chọn theo §6.1; `mole`, `scar`, `freckle_field` luôn cần chọn thủ công từng điểm. | Concept §4.2, BR-015, FR-092 |
| REQ-R02-13 | Optional | **Hoãn sau v1.** WHERE giảm nếp nhăn được triển khai, lớp `wrinkle` SHALL nâng rãnh tối trên B0 bằng Frangi đa thang theo `blemish-rules.md` §6, giữ dải P; `r_w = (amount/100)·(1 − keep/100)`, trần 0,9. | FR-085, US-063 |
| REQ-R02-14 | Ubiquitous | Lớp `dark_circle` SHALL dùng mask `under_eye_l/r` của M04 và màu má cùng người từ `skin_sample_patches` M03; ưu tiên má cùng bên, kế đến má bên kia. Hai má đều không đủ tin cậy thì bỏ qua (`no_reference`). Tính ΔL, trần và hồi chroma tần số thấp theo `blemish-rules.md` §7; giữ dải P. | FR-086, US-063, 05_RETOUCH §4 |
| REQ-R02-15 | Event | WHEN người dùng xác nhận `ret_apply_auto`, hệ thống SHALL bổ sung phần R02 vào cùng giao dịch và hợp đồng R01. Dò ở sensitivity 50 và giữ nốt ruồi/tàn nhang; dùng level và Context Profile theo §6.1 với trần nguồn tự động R06. Tắt tự chọn theo REQ-R02-17; giữ các lựa chọn tay đã lưu. Level 0 bỏ lớp tự động trong vùng chọn qua `ret_layer_delete`. | Concept §4.2, BR-008, FR-128, 09_BEAUTY §4 |
| REQ-R02-16 | Ubiquitous | Heuristic ở sensitivity 50 SHALL đạt recall ≥ 0,75 và precision ≥ 0,80 trên bộ giữ kín (§8 của hợp đồng quy tắc); ≤ 2 % nốt ruồi có nhãn bị tự chọn. Nếu trượt floor thì chưa phát hành luồng dò/xóa tự động. Ngưỡng classifier hậu v1 là recall ≥ 0,85 và precision ≥ 0,80 (DEC-075). | FR-089, IMP-AI-010 |
| REQ-R02-17 | Ubiquitous | Hệ thống SHALL kiểm công bằng theo Monk (R01 `skin-common.md` §7): chênh recall và precision ≤ 5 điểm % (mục tiêu ≤ 3), chênh chọn nhầm nốt ruồi/tàn nhang ≤ 2 điểm %, chênh mức giảm ΔE00 dưới mắt–má ≤ 5 điểm %. Nếu thiếu mẫu hợp lệ hoặc vượt gate, giữ dò ở chế độ đề xuất không chọn sẵn khi đã đạt floor REQ-R02-16; chưa bật quầng thâm tự động khi gate tương ứng chưa đạt. Báo cáo CI95 và BAP. | DEC-031, Constitution 7.4 |
| REQ-R02-18 | Ubiquitous | Ở mặc định mọi level, sau lớp R02 TRS má SHALL ≥ 0,95 trên bộ ảnh thật G3 và trên cảnh tổng hợp mật độ thực tế gồm 3–5 đốm trên nền SYN-SKIN ở cả W_f = 384 và 560 px. Cảnh dày SYN-BLEM dùng tiêu chí so với da sạch và oracle tại AC-R02-05. Vùng heal SHALL không lộ, với ΔE00 trung bình vành biên [1,4r; 1,8r] giữa trước/sau ≤ 1,5 và độ lớn bước ΔL qua biên ≤ 0,02. | Concept §4.1–4.2, FR-090, CHG-0106 |
| REQ-R02-19 | State | WHILE mặt có mask tương ứng `low_confidence`, cờ `profile` hay `occluded_partial`, hệ thống SHALL bỏ qua mặt đó ở `ret_apply_auto` với lý do `ai_low_confidence`. Dò trực tiếp vẫn dùng được nơi có mặt và mặt nạ hợp lệ; luôn giữ bảo vệ và yêu cầu xác nhận. | REQ-M04-08, REQ-M03-07 |
| REQ-R02-20 | Unwanted | IF FaceSet đã phân tích rỗng THEN hệ thống SHALL trả `E_NO_FACE`. Nếu mặt gốc có W_f < 96 px hoặc có cờ `too_small` thì bỏ qua, lý do `face_too_small`; mặt không có landmark không dùng được. Trước phân tích hoặc khi mask bắt buộc chưa sẵn sàng dùng lỗi theo hợp đồng IPC. | REQ-M04-17 |
| REQ-R02-21 | Ubiquitous | Hệ thống SHALL đạt ngân sách p95 §5 cho dò mỗi mặt, heal, chỉnh điểm và quầng thâm; dùng worker có thể hủy. | 05_RETOUCH §8, NFR-004 |
| REQ-R02-22 | Ubiquitous | Hệ thống SHALL lưu lớp v1 theo `contracts/blemish.schema.json` ở `/retouch/layers` (P02 N15, P13 sidecar v3 gốc và snapshots), với `face_ref` cấp lớp. Chỉ lưu điểm đã áp hoặc bị bỏ chọn rõ ràng, kể cả khi dò lại; ứng viên thô và điểm tự bỏ chọn chỉ ở bộ nhớ phiên. Thứ tự theo R01/DEC-074. | REQ-P13-03, DEC-033 |
| REQ-R02-23 | Event | WHEN lớp R02 đổi, hệ thống SHALL cập nhật `SkinMetrics.{blemish_healed, heal_area_pct, dark_circle_dl}` cho R06; `wrinkle_factor` = 0 ở v1. Dùng hook R01 và để R06 hiển thị cảnh báo. | FR-129, IMP-RET-010 |
| REQ-R02-24 | Ubiquitous | Mọi control R02 SHALL dùng key i18n theo §6.2, đủ bốn trường vi/en và tooltip ngắn ≤ 80 ký tự. Overlay SHALL dùng hình theo trạng thái bên cạnh màu; Tab/Space cho duyệt và bật/tắt. | Constitution 5, 6, 11, NFR-051, NFR-054 |
| REQ-R02-25 | Ubiquitous | Tọa độ, patch, mask và thống kê màu SHALL ở cục bộ. Dò/heal không truy cập mạng; log không chứa tọa độ, patch hay đường dẫn đầy đủ. Bộ QA chỉ dùng ảnh có release kiểm thử; nếu huấn luyện hậu v1 cần release cho phép rõ việc huấn luyện. | Constitution 1.3–1.4, NFR-046, RISK-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R02-01** (REQ-R02-01, REQ-R02-02, REQ-R02-03)
  - Given SYN-BLEM (da tổng hợp SYN-SKIN của R01 + 40 đốm Gauss biết vị trí/r/tương phản, 10 đốm trên vùng `protect`), When dò sens 50 hai lần (CPU và GPU), Then mọi đốm r ∈ [0,004; 0,03]·W_f và c ≥ 2,6 được tìm (recall 100 %), 0 đề xuất trong vùng bảo vệ/tóc/dưới mắt, danh sách CPU = GPU = lần 2 (cùng id, thứ tự).
  - Kiểm chứng: TC-UNIT-BLM-001, TC-UNIT-BLM-002
- **AC-R02-02** (REQ-R02-04, REQ-R02-05)
  - Given SYN-BLEM có đốm đỏ, đốm nâu, nốt ruồi tròn tối, vệt dài, cụm 30 chấm nhỏ đều, When dò, Then kind đúng ≥ 95 % đốm tổng hợp; cụm chấm → `freckle_field`, `keep_default = true`; đổi độ sáng toàn ảnh ×0,5 và ×2 (pha da khác nhau) → cùng kind (ngưỡng tương đối).
  - Kiểm chứng: TC-UNIT-BLM-003
- **AC-R02-03** (REQ-R02-06)
  - **Hoãn sau v1.** Given model mock qua gate và model vắng, When dò, Then hợp nhất score/kind đúng REQ-R02-06 và quay về heuristic khi model vắng.
  - Kiểm chứng: TC-INT-BLM-001
- **AC-R02-04** (REQ-R02-07, REQ-R02-08, REQ-R02-22)
  - Given ảnh có 25 đề xuất, When loại 3 điểm, áp các điểm còn chọn, lưu/mở lại rồi dò lại, Then chỉ điểm đã áp hoặc đã loại rõ ràng được lưu, ID ổn định ở cùng đầu vào và lựa chọn tay được giữ. Tắt một điểm đã áp đạt ΔE00 max ≤ 0,1 trong 1,5r so với chồng lớp không áp điểm đó; mỗi lần xác nhận hoặc tắt điểm đã áp là một bước History.
  - Kiểm chứng: TC-INT-BLM-002, TC-E2E-BLM-001
- **AC-R02-05** (REQ-R02-09, REQ-R02-10, REQ-R02-11, REQ-R02-18)
  - Given bộ G3 và SYN-BLEM, When heal tất cả điểm đã chọn (patch), Then nguồn patch nằm trong da cùng mặt, ngoài protect, E(P) đĩa đích / vành ∈ [0,7; 1,3], ΔE00 trung bình trên vành [1,4r; 1,8r] ≤ 1,5 và |ΔL| qua biên 1,6r ≤ 0,02. Điểm không có nguồn hợp lệ bị bỏ qua.
  - Trên bộ ảnh thật G3, TRS má trước → sau vá ≥ 0,95 ở mọi level mặc định. Cảnh tổng hợp mật độ thực tế trên nền SYN-SKIN dùng 3–5 đốm cố định trước khi đo và đạt cùng ngưỡng ở mọi level mặc định tại W_f = 384 và 560 px.
  - Trên SYN-BLEM ở cả W_f = 384 và 560 px, với các level có heal và khi vá đủ 25 điểm, TRS thực đo / TRS của oracle thay vùng vá bằng SYN-SKIN sạch ≥ 0,98 và TRS từ SYN-SKIN sạch → sau vá ≥ 0,95. TRS thực đo trước → sau vá đạt ≥ 0,97 ở level 1, ≥ 0,93 ở level 2/3 và ≥ 0,90 khi vá đủ 25 điểm.
  - Kiểm chứng: TC-GOLD-BLM-001, TC-UNIT-BLM-004
- **AC-R02-06** (REQ-R02-12, REQ-R02-15)
  - Given BAP set, When `ret_apply_auto` level 1/2/3 và Context Profile `elderly`, `newborn`, `mens`, Then tập kind tự chọn đúng §6.1, `mole`/`scar`/`freckle_field` không bao giờ tự chọn; `dark_circle` có đúng tham số; `amount` 50 cho kết quả trung điểm (ΔE00 ≤ 0,5 so nội suy tuyến tính).
  - Kiểm chứng: TC-INT-BLM-003, TC-GOLD-BLM-002
- **AC-R02-07** (REQ-R02-13)
  - **Hoãn sau v1.** Given SYN-WRINKLE (rãnh tối hình sin dài, độ sâu biết trước, trên nền kết cấu P), When `wrinkle` amount 100 keep 0 / 50 / 100, Then độ sâu rãnh giảm 85–90 % / 43–47 % / 0 %; năng lượng P thay đổi ≤ 2 %; đốm tròn (không phải rãnh) không bị ảnh hưởng (> 90 % biên độ còn lại); nếp vùng rãnh mũi–má giảm ≤ 50 % mức trán ở cùng tham số.
  - Kiểm chứng: TC-UNIT-SKIN-040, TC-GOLD-SKIN-040
- **AC-R02-08** (REQ-R02-14)
  - Given G3 (mặt có quầng), When `dark_circle` 0/50/100, Then ΔE00 trung bình dưới mắt–má giảm ≥ 25 % (50) và ≥ 40 % (100); không nâng B1 vượt L_ref + 0,01 và không tăng L ở pixel B1 vốn trên trần; C*ab dưới mắt sau ≥ 0,8 × C*ab má (không xám); năng lượng P vùng dưới mắt đổi ≤ 3 %.
  - Kiểm chứng: TC-GOLD-SKIN-041, TC-UNIT-SKIN-041
- **AC-R02-09** (REQ-R02-16)
  - Given bộ giữ kín ≥ 100 ảnh có release (≥ 2 người gán, bất đồng giải bằng người thứ ba), When dò heuristic ở sens 50, Then recall ≥ 0,75, precision ≥ 0,80 và nốt ruồi có nhãn bị tự chọn ≤ 2 %.
  - Kiểm chứng: TC-GOLD-BLM-003
- **AC-R02-10** (REQ-R02-17)
  - Given bộ nhãn phân nhóm Monk (n ≥ 30 mặt/nhóm hoặc "không đủ dữ liệu"), When đo, Then chênh recall/precision ≤ 5 điểm %, chênh tự chọn nhầm nốt ruồi/tàn nhang ≤ 2 điểm %, chênh mức giảm quầng thâm ≤ 5 điểm %; báo cáo CI95 và kiểm chế độ chỉ đề xuất hoặc chưa bật tự động theo REQ-R02-17.
  - Kiểm chứng: TC-GOLD-BLM-004
- **AC-R02-11** (REQ-R02-19, REQ-R02-20)
  - Given mặt bị che (low_confidence), mặt nghiêng `profile`, mặt 80 px và ảnh phong cảnh, When `ret_apply_auto{level:"natural"}` và `ret_blemish_detect`, Then không lớp tự động cho mặt che/nghiêng/nhỏ (lý do đúng); dò trực tiếp mặt che với mask hợp lệ vẫn trả đề xuất; ảnh phong cảnh → `E_NO_FACE`. Kiểm thêm stale request, hủy và giới hạn IPC theo hợp đồng.
  - Kiểm chứng: TC-INT-BLM-004
- **AC-R02-12** (REQ-R02-21)
  - Given 24MP 1 mặt và 45MP 6 mặt, Tier A/B/C và CPU, When dò, áp 50 điểm, bật/tắt điểm, kéo dark_circle, Then đạt bảng §5.
  - Kiểm chứng: TC-PERF-BLM-001, TC-PERF-BLM-002
- **AC-R02-13** (REQ-R02-23)
  - Given R06 mock, When áp/bỏ điểm và đổi dark_circle, Then `SkinMetrics` có `blemish_healed`, `heal_area_pct` (diện tích heal/diện tích face_skin), `wrinkle_factor` = 0 ở v1, `dark_circle_dl` = ΔL trung bình; không cảnh báo UI riêng từ R02.
  - Kiểm chứng: TC-INT-BLM-005
- **AC-R02-14** (REQ-R02-24)
  - Given locale vi/en và trình đọc NVDA, When duyệt đề xuất bằng Tab/Space, Then mỗi điểm đọc được "loại, điểm tin cậy, đã chọn/chưa"; overlay dùng hình (tròn đặc = chọn, tròn rỗng = bỏ, tam giác = giữ) ngoài màu; key đủ 4 trường, ≤ 80 ký tự.
  - Kiểm chứng: TC-E2E-BLM-002
- **AC-R02-15** (REQ-R02-25)
  - Given proxy đếm mạng và log `trace`, When dò/heal 20 ảnh, Then 0 byte mạng, log không có toạ độ/đường dẫn đầy đủ; manifest bộ QA chỉ chứa mẫu có release kiểm thử.
  - Kiểm chứng: TC-INT-BLM-006

## 5. Ngân sách phi chức năng
Cổng hiệu năng p95. Hàng dò áp cho mỗi mặt trong RAW 24 MP, W_f ≈ 1500 px; bài ảnh nhóm báo riêng tổng trên sáu mặt.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Dò (LoG 5 thang × 2 kênh + lọc + kind), mỗi mặt | ≤ 150 ms | ≤ 400 ms | ≤ 1,0 s | ≤ 1,2 s | TC-PERF-BLM-001 |
| Heal 50 điểm patch (preview) | ≤ 120 ms | ≤ 300 ms | ≤ 800 ms | ≤ 900 ms | TC-PERF-BLM-002 |
| Bật/tắt 1 điểm → frame | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-BLM-002 |
| dark_circle, phần preview | ≤ 2 ms | ≤ 6 ms | ≤ 15 ms | ≤ 40 ms | TC-PERF-BLM-002 |
| Export 24MP (50 điểm + dark_circle) | ≤ 0,5 s | ≤ 1,2 s | ≤ 3 s | ≤ 3 s | TC-PERF-BLM-002 |
- Dò chạy nền (worker), không chặn frame (Constitution 3.4); hủy được. **VRAM:** ≤ 64 MB thêm (tháp LoG theo ROI mặt).
- **Chất lượng:** recall/precision §3 REQ-R02-16; giữ kết cấu REQ-R02-18; golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99 (bảng "Skin smooth / retouch"); bias Monk ≤ 5 điểm % (gate).

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định theo level & Context Profile
| Level | Kind đề xuất chọn (`blemish`) | `dark_circle` amount |
|---|---|---|
| 0 | (không dò) | — |
| 1 (`light`) | `acne` | — |
| 2 (`natural`) | `acne`, `dark_spot` | 30 |
| 3 (`studio`) | `acne`, `dark_spot` | 50 |

- Dò trực tiếp dùng tập kind level 1 khi chưa có mặc định phiên. `mole`, `scar`, `freckle_field` không tự chọn. `sensitivity` mặc định 50.
- Dùng ID `newborn`, `elderly`, `mens`, `corporate` của `context_profiles.json`; alias cũ `male` → `mens` theo DEC-097. `newborn` không áp R02; `elderly` kẹp quầng thâm ở 20; `mens` và `corporate` chỉ chọn `acne`. Giới hạn ngữ cảnh chỉ hạ mức tự động và không tạo hiệu ứng vốn tắt ở level hiệu lực. ID thiếu/không biết dùng fallback R01/R06. Chọn profile chỉ đổi mặc định; áp lên ảnh cần xác nhận.
### 6.2 i18n & tooltip
- Dùng `retouch.heal.auto_detect`, `retouch.skin.acne`, `retouch.skin.dark_circle` đã có trong vi/en. Chỉnh nội dung tại task UI để mô tả heuristic, duyệt và xác nhận.
- Key control thêm ở task UI: `retouch.heal.sensitivity`, `retouch.heal.blemish_amount`, `retouch.heal.apply`, `retouch.skin.dark_circle_amount`. Mỗi key có `label`, `tooltip_short`, `tooltip_long`, `guide_anchor`. Dùng chuỗi phụ vi/en `retouch.heal.kind_<kind>`, `retouch.heal.info_no_source`, `retouch.skin.info_no_reference`; không bọc chuỗi phụ như control. Dùng key lỗi F04 có sẵn theo hợp đồng IPC.
- Dùng anchor đã có ở cả hai bản `06-retouch-da#xoa-vat-the` (review) và `06-retouch-da#da-nang-cao` (quầng thâm).
### 6.3 Rào chắn thẩm mỹ & A11y
- Giữ nốt ruồi, tàn nhang và sẹo mặc định. Chỉ nâng quầng thâm về màu tham chiếu của chính người được chụp, có trần mức nâng. Hiện cường độ và dùng Before/After và Undo dùng chung.
- Gọi là "khuyết điểm tạm thời/vết thâm"; không gắn tông da với đẹp/xấu. Duyệt bằng bàn phím theo REQ-R02-24.

## 7. Dữ liệu & hợp đồng
- [Quy tắc heuristic, nghiệm thu và dữ liệu](contracts/blemish-rules.md), [kiểu Rust](contracts/blemish_types.rs), [schema lớp v1](contracts/blemish.schema.json), [IPC v1](contracts/ipc-blemish.md).
- P02 ánh xạ `/retouch/layers` → N15 (đầu vào N14 + A04), schema giới hạn 64 lớp/ảnh. Mask A03/A04 dùng `/ai/parsing` sẵn có; R02 đọc kết quả và không làm dirty A02/A03 khi đổi slider. M06 Heal/Clone/Remove độc lập dùng `/heal/ops` → N04R; R02 chỉ gọi thuật toán M06 trong N15. P13 đã liệt kê kiểu lớp R02 ở schema v3; chi tiết schema thuộc R02.

## 8. Rủi ro & phụ thuộc
- SPEC-M06 còn Draft, cần cổng engine patch `T-M06-08` và FTO DEC-040/067 trước bật heal. Phụ thuộc M03 cho FaceSet/landmark, M04 Reduced/A04 cho mặt nạ, R01 cho dải B0/B1 và N15, P13 cho History và tham chiếu mặt, R06 cho trần và cảnh báo.
- BLK-002: cần ảnh có release và đủ nhóm Monk; tương phản đỏ thấp, râu/tàn nhang và trang điểm là rủi ro cho chất lượng detector. Ngưỡng, BAP, tile parity và ngân sách Tier A/B/C vẫn cần bằng chứng trước phát hành.

## 9. Câu hỏi mở (đã đóng tại Gate S1/S2)
- [x] Q1 — Duyệt heuristic recall ≥ 0,75 / precision ≥ 0,80 với duyệt tay và gate Monk. DEC-075 đã chốt floor; ngưỡng FR-089 cho classifier giữ ở hậu v1 vì IMP-AI-010 chưa cần để hoàn tất v1.
- [x] Q2 — Dùng `HealEngine::heal` theo REQ-M06-18/T-M06-08 với ROI, đĩa và offset tất định; mock chỉ dùng trong test. M06 đã có API dùng chung; LaMa hoãn vì DEC-064 và phạm vi v1.
- [x] Q3 — Tái dùng ảnh BAP có release kiểm thử và bổ sung hai đầu thang Monk; bộ giữ kín ≥ 100 ảnh và ≥ 30 mặt đủ số đo mỗi nhóm. T-R02-14 chuẩn bị bộ gán nhãn, có hai người gán và người thứ ba phân xử. Chia 60/40 theo người để giữ độc lập phép đo, nên tổng bộ cần ≥ 250 ảnh; không dùng dữ liệu này để huấn luyện ở v1.
- [x] Q4 — Giữ tàn nhang mặc định, giống nốt ruồi và sẹo. Quyết định từng điểm thuộc người dùng, theo Hiến chương 7.4 và Concept §4.1.
- [x] Q5 — Duyệt bảng p95 §5, 400 ms GPU Tier B cho mỗi mặt trên RAW 24 MP. Đo tổng sáu mặt riêng và giữ ngân sách slider DEC-023.
- [x] Q6 — R02 giữ quầng thâm (Should); hoãn nếp nhăn (Could) để hoàn tất v1. Đỏ da lan tỏa/đều màu thuộc R03, mạch máu tròng trắng thuộc R04.
- [x] Q7 — Dùng bốn ID đã có trong JSON và alias `male` → `mens` theo DEC-097, qua mặc định R06/L04. ID thiếu/không rõ dùng fallback, không tạo profile mới.
- [x] Q8 — Chỉ lưu điểm đã áp hoặc người dùng bỏ chọn rõ ràng; đề xuất tự bỏ chọn được tái tạo khi yêu cầu dò. P02/P13 đã chứa envelope, loại lớp và migration cần thiết; không bump schema.
- [x] Q9 — Dùng hệ số trong hợp đồng làm baseline, hiệu chỉnh bằng split 60 % và BAP trước khi đóng băng `impl_version`; bộ giữ kín dùng để xác nhận. Thay ngưỡng đã khóa qua CHG; mở lại ảnh giữ các điểm đã lưu, không tự dời điểm.
