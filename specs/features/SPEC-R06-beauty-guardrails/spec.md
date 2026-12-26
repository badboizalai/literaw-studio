---
id: SPEC-R06
title: "Engine rào chắn thẩm mỹ G-01..G-13: luật khai báo đọc SkinMetrics/FeatureMetrics/LiquifyMetrics + ngữ cảnh, cảnh báo không chặn có giải thích (i18n + tooltip), hành động một bước, auto-limit chỉ cho nguồn tự động có báo cáo, mặc định 15 Context Profile cho R01–R05, công bằng Monk"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Trend Curator + UX (C — ngưỡng, văn bản, mặc định ngữ cảnh, BAP) · QA (C — unit từng luật, E2E cảnh báo, bias Monk) · Content (C — thông điệp vi/en) · PO (C — chính sách bỏ qua/tắt)
refs:
  fr: [FR-128, FR-129, FR-130, FR-131, FR-105, FR-100]
  us: [US-066, US-069, US-047]
  nfr: [NFR-004, NFR-034, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-009, BR-010, BR-011, BR-012, BR-013, BR-014]
  imp: [IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-031, DEC-071, DEC-072, DEC-073, DEC-074, DEC-076, DEC-078, DEC-079, DEC-080, DEC-081, DEC-083, DEC-084, DEC-085, DEC-088, DEC-089, DEC-118, DEC-151, DEC-154]
  risk: [RISK-006, RISK-007]
  blk: [BLK-002]
  depends: [SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-R05, SPEC-P02, SPEC-P13, SPEC-F04, SPEC-F05, SPEC-M04]
  consumers: [SPEC-L01, SPEC-L04, SPEC-U08, SPEC-U03]
---
# SPEC-R06 — Engine rào chắn thẩm mỹ + mặc định Context Profile

> Thuật ngữ: Concept Clarity §2 (**Guardrail** = cảnh báo **không chặn**; **Context Profile** = bộ mặc định + giới hạn theo tình huống, 15 ngữ cảnh), §4.1–4.2 (TRS, liquify %, ngưỡng level, G-01/G-02), §4.3 BAP, §5 (nguyên tắc 3 "tự nhiên trước", 5 "giải thích được"). Hiến chương 5–6 (i18n, tooltip), 7.1 (mặc định dưới ngưỡng; mức mạnh do người dùng chủ động), 7.2 (ngữ cảnh), 7.3, 7.4. Quyết định: **DEC-071** (TRS; G-01 < 0,9 × TRS_min, G-02 < 0,15), **DEC-076** (ΔL* da ≤ +6, ≤ +4 doanh nghiệp, mặt–cổ), DEC-031/072 (bias), DEC-073 (đo Lab D50), DEC-074, DEC-078, DEC-007/010/011. Nguồn luật: `09_BEAUTY_STANDARDS_CONTEXT.md` §8 (bảng G-01..G-11, thông điệp vi/en), §3.2, §4, §4.1, §5; BR-011..BR-014; `05_RETOUCH_ENGINE.md` §7 (plastic score, panel "Mức độ chỉnh sửa"); `context_profiles.json` (15 ngữ cảnh). Số đo đầu vào: `SPEC-R01/contracts/skin-common.md` §5 (`SkinMetrics`, R01–R03), `SPEC-R04/contracts/feature-color-math.md` §6 (`FeatureMetrics`), `SPEC-R05/contracts/liquify-models.md` §4 (`LiquifyMetrics`). Luật chi tiết: `contracts/guardrail-rules.md`; mặc định ngữ cảnh: `contracts/context-defaults.md`.
>
> **Clean-room:** engine là logic nghiệp vụ dự án tự đặc tả từ tài liệu nội bộ trên; không tham chiếu mã/ngưỡng của sản phẩm bên thứ ba.

## 1. Bối cảnh & mục tiêu
Mọi tính năng làm đẹp của R01–R05 xuất **số đo** nhưng không tự cảnh báo. R06 là nơi duy nhất biến số đo + ngữ cảnh chụp thành **cảnh báo không chặn, có giải thích** (FR-129, US-066, US-069, BR-011..014): mỗi luật G-xx là một hàm thuần, xác định, kiểm thử được từng luật; mỗi cảnh báo có thông điệp i18n, tooltip 4 trường, nút "Tại sao?" tới sổ hướng dẫn và hành động một bước ("Về mức tự nhiên", "Khôi phục kết cấu", "Giảm về ngưỡng"). R06 **không bao giờ âm thầm sửa** lựa chọn của người dùng: chỉnh tay chỉ bị giới hạn bởi trần tuyệt đối nằm sẵn trong thuật toán R04/R05 (hiển thị); R06 chỉ áp **auto-limit** cho các nguồn tự động (1-click, preset, đồng bộ) và luôn báo cáo những gì đã giữ lại. Phiên ảnh đích có báo cáo còn hiệu lực cung cấp "Áp đủ mức". R06 cũng sở hữu **phân giải Context Profile** → mặc định/ngưỡng cho R01–R05 (dữ liệu và UI ngữ cảnh thuộc SPEC-L04).

Người hưởng lợi: photographer cưới (cảnh báo trước khi da nhựa/méo — US-066, US-069), retoucher ảnh viện (biết vì sao, sửa một chạm), người chụp kỷ yếu/doanh nghiệp (ngữ cảnh đặt mặc định đúng — US-047, BR-009), mọi tông da (ngưỡng tương đối, kiểm thử công bằng).

## 2. Phạm vi
- **Trong phạm vi:**
  - `GuardrailEngine`: bảng luật khai báo G-01..G-13 (G-12 và G-13 chỉ mức vàng theo Q-13 Gate G0), đánh giá thuần theo mặt/ảnh, mức `info`/`yellow`/`red`, trễ (hysteresis), debounce, hoãn khi đang kéo.
  - Đối tượng cảnh báo (key i18n, tham số ICU, tooltip, guide anchor, giá trị/ngưỡng, `faceId`, hành động) + IPC `guard_*` + sự kiện.
  - Hành động: Về mức tự nhiên, Khôi phục kết cấu, Giảm về ngưỡng, Bật giữ đường thẳng, Tại sao?, Bỏ qua trong phiên — mỗi hành động sửa tham số là **một bước lịch sử** có xem trước thay đổi.
  - `limit()` cho nguồn tự động (`auto`, `preset`, `sync`, `natural`) với `LimitReport` + "Áp đủ mức".
  - Phân giải Context Profile (15 + `none`) → `ResolvedContext` (level, smoothing, trần liquify mặt/mắt, ΔL* cảnh báo, grain, luật bật/tắt và ngưỡng từ dữ liệu profile) và bảng mặc định cho R01–R05.
  - Panel "Mức độ chỉnh sửa" (thanh Da / Hình dạng / Màu / Mắt–răng, có nhãn chữ) + `plastic`, `level` trong `ret_get_metrics`.
  - Số đo `skin_line_dev_deg` (vectorscope) cho G-06.
  - Kiểm thử: unit từng luật (biên ngưỡng, trễ), E2E cảnh báo/hành động, công bằng Monk (tỉ lệ cảnh báo).
- **Ngoài phạm vi (Out of scope):**
  - Tính TRS/SkinMetrics (R01–R03), FeatureMetrics (R04), LiquifyMetrics/`scale_to_caps` (R05).
  - Nội dung 15 profile, UI chọn ngữ cảnh, tự nhận ngữ cảnh, profile tùy chỉnh lưu/xuất (FR-131), gợi ý preset (FR-132) — **SPEC-L04**; R06 sở hữu hợp đồng phần retouch/guardrail và phân giải dữ liệu L04 cung cấp.
  - Áp preset/Amount (SPEC-L01), hàng đợi batch/sync (SPEC-U08) — R06 chỉ cung cấp `limit()` và luật G-10 theo sự kiện.
  - Ghi metadata "ảnh đã chỉnh" khi export (G-09 chỉ gợi ý; SPEC-P12).
  - Gắn nhãn pháp lý theo thị trường (chỉ thông tin, không tư vấn).
  - **Hoãn sau v1:** lưu bỏ qua vào sidecar, công tắc cảnh báo toàn app, tự chỉnh ngưỡng/tắt luật theo ngữ cảnh, phím tắt riêng, preset/1-click hàng loạt ngoài luồng U08, áp trần đổi dáng thân (R07) và so nhận diện bằng embedding. G-13 v1 chỉ dùng số đo hình học của R05.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R06-01 | Ubiquitous | `GuardrailEngine::evaluate(inputs, ctx, state)` SHALL là hàm thuần, xác định (cùng đầu vào ⇒ cùng danh sách cảnh báo, thứ tự ổn định theo mức, mã luật, `face_id`), đánh giá bảng luật khai báo trong `contracts/guardrail-rules.md` cho từng mặt và cho ảnh. | FR-129, IMP-RET-010, NFR-034 |
| REQ-R06-02 | Ubiquitous | Đầu vào SHALL gồm `SkinMetrics` (R01–R03), `FeatureMetrics` (R04), `LiquifyMetrics` (R05) ghép theo `face_id` của M03, số đo ảnh (`skin_line_dev_deg` mỗi mặt, `/effects/grain/amount` của P02, `image_line_bend_count`), sự kiện batch và `ResolvedContext`; điều kiện thiếu số đo SHALL được bỏ qua. Bỏ luật nếu thiếu tất cả số đo liên quan. | skin-common.md §8, NFR-064 |
| REQ-R06-03 | Ubiquitous | **G-01** (vàng) SHALL bật cho mặt khi (`trs_reliable` ∧ TRS < 0,9 × TRS_min(L_ref)) ∨ `smoothing_pct` > T_s, với TRS_min theo level 0–3 = {1,00; 0,75; 0,55; 0,40}, L_ref = max(1, level ngữ cảnh) (không ngữ cảnh: max(1, `level_effective`)), T_s = min(70; 1,3 × `default_smoothing_pct` ngữ cảnh) nếu có profile và smoothing > 0, ngược lại 70. | DEC-071, BR-011, 09_BEAUTY §8, Concept §4.2 |
| REQ-R06-04 | Ubiquitous | **G-02** (đỏ) SHALL bật khi `trs_reliable` ∧ TRS < 0,15 và SHALL thay thế G-01 của cùng mặt. | DEC-071, 09_BEAUTY §8 |
| REQ-R06-05 | Ubiquitous | **G-03** (mắt) SHALL bật vàng khi abs(`eye_pct`) lớn nhất > T_y = min(10; trần mắt ngữ cảnh) (trần ngữ cảnh 0 ⇒ T_y = 0,5; không ngữ cảnh ⇒ 5) và đỏ khi > T_r = 12 (DEC-083), với tham số `{x}` = phần trăm làm tròn 1 chữ số. | 09_BEAUTY §3.2, §8, FR-105, US-069 |
| REQ-R06-06 | Ubiquitous | **G-04** (hình dạng mặt) SHALL bật đỏ khi abs(`jaw_pct`) > 8 ∨ abs(`nose_width_pct`) > 10 ∨ abs(`mouth_pct`) > 10 ∨ `disp_max_pct` > 6, và vàng khi `disp_max_pct` > trần mặt ngữ cảnh T_f (0 ⇒ 0,5; không ngữ cảnh ⇒ trần level Concept §4.2) ∨ abs(`jaw_pct`) > 4 ∨ abs(`nose_width_pct`) > 5 ∨ abs(`mouth_pct`) > 5; tham số `{part}` = thành phần kích hoạt có tỉ lệ so ngưỡng lớn nhất ở mức đang báo. | 09_BEAUTY §3.2, §8, BR-012, FR-105 |
| REQ-R06-07 | Ubiquitous | **G-05** (vàng) SHALL bật khi ΔL* trung bình da mặt (`SkinMetrics.mean_dlab[0]`, Lab D50) > T_L (8; hoặc `max_delta_L` ngữ cảnh, = 4 với `corporate`) ∨ (ΔE00 mặt–cổ sau > 4 ∧ tăng so với trước > 0,5); chỉ dùng đại lượng **tương đối** so với ảnh trước retouch. Ngưỡng cảnh báo độc lập với trần hiệu ứng `skin_tone` do R03 áp theo DEC-076 (≤ +6; doanh nghiệp ≤ +4). | 09_BEAUTY §2.5, §4.1, §8, DEC-076, BR-013 |
| REQ-R06-08 | Ubiquitous | **G-06** (vàng) SHALL bật khi `skin_line_dev_deg` > 12 với `skin_line_dev_deg` = khoảng cách góc tới 123° của góc vectorscope `atan2(Cr, Cb)` của màu da trung bình (mask `face_skin`) trên ảnh hiển thị preview (sRGB, Y'CbCr BT.709), bỏ qua khi chroma vectorscope < 0,02, khi đã chủ động chọn `tone_preset` khác `keep` (`null` tương đương `keep`) hoặc ngữ cảnh tắt G-06 (`night_neon`). | 09_BEAUTY §2.2, §8, FR-130 |
| REQ-R06-09 | Ubiquitous | **G-07** (vàng) SHALL bật khi ngữ cảnh = `corporate` ∧ ∃ mặt (`level_effective` ≥ 2 ∨ (liquify `active` ∧ (`disp_max_pct` > 0,5 ∨ abs(`eye_pct`) > 0,5))). | 09_BEAUTY §4 (#4), §8 |
| REQ-R06-10 | Ubiquitous | **G-08** (vàng) SHALL bật khi `line_bend_count` > 0 của bất kỳ mặt nào hoặc `image_line_bend_count` > 0 (độ cong > max(2 px; 0,4 % độ dài) ở độ phân giải export, SPEC-R05). | 09_BEAUTY §3.2, §8, FR-105 |
| REQ-R06-11 | Ubiquitous | **G-09** (thông tin) SHALL bật một lần mỗi ảnh khi ngữ cảnh ∈ {`beauty_ad`, `fashion`} ∧ (abs(`eye_pct`) > 5 ∨ abs(`jaw_pct`) > 4 ∨ abs(`nose_width_pct`) > 5 ∨ abs(`mouth_pct`) > 5 ∨ `disp_max_pct` > 3), thông điệp trung tính, không khẳng định nghĩa vụ pháp lý. | 09_BEAUTY §5, §8 |
| REQ-R06-12 | Event | WHEN đồng bộ lô U08 thực sự thay đổi retouch của ≥ 10 ảnh đích `graduation` và mỗi ảnh đạt level hiệu lực cuối ≥ 2 sau auto-limit (kể cả lớp tay được giữ), hệ thống SHALL phát **G-10** (thông tin) trong kết quả thao tác đó. | 09_BEAUTY §4 (#3), §8 |
| REQ-R06-13 | Ubiquitous | **G-11** (thông tin) SHALL bật khi ngữ cảnh = `corporate` ∧ lượng grain (SPEC-L03) > 10 `[ƯỚC LƯỢNG]`. | 09_BEAUTY §8 |
| REQ-R06-14 | Ubiquitous | Khi có số đo R04/R05, **G-12** (vàng) SHALL bật khi `teeth_l_star[1]` > 90 ∨ `sclera_l_star[1]` > 90 ∨ `iris_contrast_ratio` < 0,9; **G-13** (vàng) SHALL bật khi `id_drift` > trần theo L_ref (0,015/0,025/0,035) ∨ `asym_pct` > 2 ∨ `Limited::Identity` có trong `limited`. | FR-100, FR-129, DEC-079, DEC-081, DEC-084, Concept Q-13 Gate G0 |
| REQ-R06-15 | Ubiquitous | Mọi cảnh báo SHALL không chặn (thao tác, lưu, export vẫn tiếp tục) và R06 SHALL không sửa bất kỳ tham số nào nếu không có hành động rõ ràng của người dùng hoặc lời gọi `limit()` từ nguồn tự động. | BR-014, Concept §2 Guardrail, Constitution 7.1 |
| REQ-R06-16 | Ubiquitous | Mỗi cảnh báo SHALL mang `{rule, severity, faceId?, metric, value, threshold, messageKey, params, actions[]}`, trong đó `messageKey` = `common.warning.guard_<rule>` (ICU tên, REQ-F05-06) và key `retouch.guard.<rule>.{label, tooltip_short, tooltip_long, guide_anchor}` (DEC-007) SHALL tồn tại ở vi và en; tooltip dài SHALL nêu số đo, ngưỡng của ngữ cảnh hiện tại và cách giảm. | Constitution 5–6, DEC-007, DEC-010, REQ-F05-06 |
| REQ-R06-17 | Event | WHEN người dùng chọn một hành động sửa tham số (bảng hành động `guardrail-rules.md` §4), hệ thống SHALL hiển thị trước danh sách thay đổi (tham số: cũ → mới), rồi áp toàn bộ trong một bước lịch sử có nhãn i18n nếu có thay đổi, và đánh giá lại luật sau khi áp. Nếu phiên bản tham số đổi từ lúc xem trước, yêu cầu xem trước lại. | FR-129, US-066, BR-014 |
| REQ-R06-18 | State | WHILE người dùng đang kéo một control (pointer/phím giữ), hệ thống SHALL cập nhật panel "Mức độ chỉnh sửa" theo số đo mới nhất nhưng SHALL hoãn hiện/ẩn thông báo cảnh báo tới 150 ms sau khi thả; cảnh báo đang hiện SHALL chỉ tắt khi số đo trở về dưới ngưỡng trừ biên trễ (`guardrail-rules.md` §2). | NFR-004, 05_RETOUCH §7 |
| REQ-R06-19 | Event | WHEN người dùng chọn "Bỏ qua", hệ thống SHALL ẩn cảnh báo đó trong EditSession theo (luật, `faceId?`, mức hiện tại), cho hiển thị lại nếu mức của cùng luật tăng hoặc khi luật khác bật (vd. G-02 thay G-01). Đóng phiên SHALL bỏ trạng thái; không ghi sidecar. | BR-014, Q7 |
| REQ-R06-20 | Event | WHEN một nguồn tự động (`auto` = 1-click, `preset` = áp preset/Amount, `sync` = đồng bộ/batch, `natural` = hành động "Về mức tự nhiên") đề xuất tham số retouch, hệ thống SHALL giới hạn chúng theo `ResolvedContext` (trần level/ngữ cảnh của R01–R04 và `scale_to_caps` của R05 cho liquify đã được xác nhận), trả `LimitReport` liệt kê từng tham số bị giữ lại (yêu cầu, áp dụng, lý do i18n) và, nếu khác rỗng, hiển thị thông báo (kèm hành động "Áp đủ mức" trong phiên ảnh có báo cáo còn hiệu lực) (áp giá trị yêu cầu cho phiên ảnh đích như chỉnh tay, một bước lịch sử, vẫn giữ trần tuyệt đối và xác nhận của R05); nguồn `manual` SHALL không bị giới hạn. | Constitution 7.1, Concept §5 nguyên tắc 5, BR-014, FR-128 |
| REQ-R06-21 | Ubiquitous | Hệ thống SHALL phân giải Context Profile theo `contracts/context-defaults.md`: 15 id của `context_profiles.json` + `none`, thành `ResolvedContext` {`retouch_level`, `smoothing_pct`, `liquify_max_pct` {face, eye, body}, `max_delta_l`, `grain_level`, luật bật/tắt, ngưỡng ghi đè}, và cung cấp `defaults_for(ctx)` cho `ret_apply_auto` của R01–R04 (R05: chỉ trần mặt/mắt, không mặc định khác 0; body chỉ là dữ liệu profile, thi hành hoãn sau v1). | FR-128, BR-008, BR-009, BR-010, Concept §2 Context Profile |
| REQ-R06-22 | Unwanted | IF dữ liệu Context Profile thiếu trường, sai kiểu hoặc ngoài khoảng (vd. trần liquify vượt trần tuyệt đối R05) THEN hệ thống SHALL kẹp về khoảng hợp lệ hoặc dùng giá trị của `none`, ghi log cấp `warn` (không dữ liệu ảnh) và hiển thị `info` một lần; không crash. | Constitution 12.1 |
| REQ-R06-23 | Event | WHEN `ret_get_metrics` được gọi hoặc số đo đổi, hệ thống SHALL tính `plastic` = clamp(0,5·(1 − TRS) + 0,25·(1 − `entropy_ratio`) + 0,25·(1 − `chroma_var_ratio`); 0; 1), `level` = max `level_effective` các mặt, và giá trị bốn thanh panel (tỉ số số đo / ngưỡng ngữ cảnh) kèm nhãn chữ "Tự nhiên / Ranh giới / Quá tay". | 05_RETOUCH §7, IMP-RET-010 |
| REQ-R06-24 | Ubiquitous | `evaluate` SHALL ≤ 1 ms cho ảnh ≤ 16 mặt (CPU Tier B); cảnh báo SHALL hiện ≤ 300 ms sau khi thả control (gồm debounce số đo 150 ms); R06 SHALL chạy ngoài đường tới hạn của frame preview (mức tăng p95 ≤ 0,5 ms ở §5). | NFR-004, DEC-023 |
| REQ-R06-25 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (4 nhóm, `skin-common.md` §7): ở mặc định mỗi level và ngữ cảnh chính, chênh tỉ lệ bật G-01/G-02/G-05/G-12 giữa các nhóm SHALL ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu); tỉ lệ G-06 trên chân dung đã cân trắng đúng chưa chỉnh SHALL ≤ 5 % tổng và chênh giữa nhóm ≤ 5 điểm %. | DEC-031, DEC-072, Constitution 7.4 |
| REQ-R06-26 | Ubiquitous | Thông báo cảnh báo SHALL được công bố cho trình đọc màn hình (aria-live polite; đỏ = assertive), có biểu tượng + chữ (không chỉ màu), mọi hành động truy cập được bằng bàn phím; văn bản SHALL trung tính, không gắn tông da/khuôn mặt với "đẹp/xấu". | Constitution 11, NFR-051, NFR-054, 09_BEAUTY §2.3 |
| REQ-R06-27 | Ubiquitous | Cảnh báo, lựa chọn bỏ qua và số đo SHALL chỉ ở cục bộ; log chỉ chứa mã luật, mức, số lượng; không toạ độ, không số đo màu da, không đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |
| REQ-R06-28 | Ubiquitous | Ở mặc định của mọi Context Profile (`ret_apply_auto` theo `defaults_for(ctx)`), bộ BAP SHALL không bật luật vàng/đỏ nào trên ≥ 95 % ảnh (mặc định "không bao giờ vượt ngưỡng mềm" — 05_RETOUCH §7). | Constitution 7.1, Concept §4.3, IMP-RET-011 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R06-01** (REQ-R06-01, REQ-R06-02)
  - Given cùng `GuardInputs` + ngữ cảnh, When `evaluate` 1000 lần (đa luồng), Then danh sách cảnh báo giống hệt và thứ tự ổn định; Given thiếu `LiquifyMetrics`, Then G-03/G-04 không bật và G-08 chỉ xét số đo đường cong cấp ảnh nếu có.
  - Kiểm chứng: TC-UNIT-GRD-001
- **AC-R06-02** (REQ-R06-03, REQ-R06-04)
  - Given ngữ cảnh `wedding` (level 2, smoothing 35), When TRS = 0,50 / 0,49 / 0,14 và `smoothing_pct` = 45 / 46 (TRS 0,8), Then G-01 tắt ở 0,50 (≥ 0,495), bật ở 0,49; G-02 (thay G-01) ở 0,14; G-01 bật khi smoothing 46 (> 45,5), tắt ở 45; `trs_reliable = false` chỉ xét smoothing; không ngữ cảnh: smoothing 71 bật, 70 tắt.
  - Kiểm chứng: TC-UNIT-GRD-002
- **AC-R06-03** (REQ-R06-05, REQ-R06-06)
  - Given `wedding` (face 4, eye 5), When `eye_pct` 5,0/5,1/12,1, Then tắt/vàng/đỏ với `{x}` = "5.1"/"12.1" theo locale; When `disp_max_pct` 4,1, `jaw_pct` −8,2, `nose_width_pct` −10,5, Then G-04 vàng/đỏ/đỏ, `{part}` đúng; `corporate` (eye 0): `eye_pct` 0,6 ⇒ vàng.
  - Kiểm chứng: TC-UNIT-GRD-003
- **AC-R06-04** (REQ-R06-07, REQ-R06-08)
  - Given ΔL* da +8,1 (bật), +4,1 trong `corporate` (bật), mặt–cổ trước 4,6 / sau 4,8 (không bật — tăng ≤ 0,5) và trước 3,5 / sau 4,2 (bật); When vectorscope da 136° (lệch 13°) với `tone_preset` = keep ⇒ G-06 bật; cùng màu với `tone_preset = cool_white` hoặc ngữ cảnh `night_neon` ⇒ không; ảnh trắng đen (chroma < 0,02) ⇒ không.
  - Kiểm chứng: TC-UNIT-GRD-004
- **AC-R06-05** (REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-13)
  - Given `corporate` + mặt level hiệu lực 2 ⇒ G-07; `corporate` + grain 11 ⇒ G-11; `beauty_ad` + `eye_pct` 6 ⇒ G-09 đúng một lần/ảnh; `line_bend_count` = 1 ⇒ G-08; cùng số đo ở `wedding` ⇒ chỉ G-08 (và G-03 nếu vượt).
  - Kiểm chứng: TC-UNIT-GRD-005
- **AC-R06-06** (REQ-R06-12)
  - Given đồng bộ thực sự đổi retouch ở 12 ảnh `graduation` và mỗi ảnh có level cuối ≥ 2 (fixture có lớp tay được giữ), Then kết quả có G-10 (thông tin) đúng một lần. Nếu chỉ 9 ảnh đạt hoặc các ảnh kết thúc ở level 1 ⇒ không cảnh báo.
  - Kiểm chứng: TC-INT-GRD-001
- **AC-R06-07** (REQ-R06-14)
  - Given v1 bật hai luật và có số đo, When L* răng sau 90,5 ⇒ G-12 vàng; `id_drift` 0,03 ở level 2 hoặc `limited ∋ identity` ⇒ G-13 vàng. Khi thiếu số đo tương ứng, bỏ điều kiện đó. Không cần embedding.
  - Kiểm chứng: TC-UNIT-GRD-006
- **AC-R06-08** (REQ-R06-15, REQ-R06-17)
  - Given có cảnh báo đỏ, When export và lưu, Then hoàn tất bình thường; tham số không đổi khi không có hành động; When chọn "Về mức tự nhiên" cho G-01 trong `wedding` (amount 62, texture 40), Then xem trước hiển thị "Mịn da 62 → 35, Giữ kết cấu 40 → 70", sau áp lịch sử +1 bước, G-01 tắt; "Giảm về ngưỡng" cho G-03 đưa `eye_pct` ≤ T_y qua `scale_to_caps`.
  - Kiểm chứng: TC-INT-GRD-002, TC-E2E-GRD-001
- **AC-R06-09** (REQ-R06-16, REQ-R06-26)
  - Given locale vi và en, When CI i18n + tooltip lint, Then mọi luật có tool-leaf đủ 4 trường và message ICU ở `common.warning`, placeholder ICU khớp giữa locale, tooltip ngắn ≤ 80 ký tự; NVDA đọc thông báo (aria-live), đỏ được đọc ngay; mọi hành động đạt bằng Tab/Enter; cảnh báo có biểu tượng + chữ.
  - Kiểm chứng: TC-E2E-GRD-002, TC-UNIT-GRD-007
- **AC-R06-10** (REQ-R06-18, REQ-R06-24)
  - Given kéo slider mịn da qua ngưỡng G-01 và lại, When đang giữ chuột, Then panel cập nhật mỗi lần số đo đổi, không toast; thả chuột ⇒ toast ≤ 300 ms; TRS dao động quanh ngưỡng ± 0,01 không làm cảnh báo nhấp nháy (trễ 0,02); `evaluate` 16 mặt ≤ 1 ms; frame preview không tăng (so với tắt R06, chênh p95 ≤ 0,5 ms).
  - Kiểm chứng: TC-E2E-GRD-003, TC-PERF-GRD-001
- **AC-R06-11** (REQ-R06-19)
  - Given G-01 vàng đã "Bỏ qua", When kéo thêm (vẫn vàng), Then không hiện lại trong cùng EditSession; khi G-02 đỏ thay G-01 ⇒ G-02 hiện. G-03 đã bỏ qua ở vàng vẫn hiện khi lên đỏ. Đóng/mở lại ảnh ⇒ tính lại và hiện cảnh báo nếu còn vượt ngưỡng; sidecar không đổi do bỏ qua.
  - Kiểm chứng: TC-INT-GRD-003
- **AC-R06-12** (REQ-R06-20)
  - Given đích `graduation` mức 1 (face 3, eye 4) và một sync đã xác nhận với đúng một mặt liên quan ở mỗi ảnh, yêu cầu `eye_size = 60` (≈ 9 %) và `skin_smooth.params.amount = 50`, When lập patch nguồn `sync`, Then eye ≤ 4 %, amount ≤ 20 (trần level 1), mỗi mục bị kẹp có lý do i18n. Ở phiên đích, "Áp đủ mức" với báo cáo còn hiệu lực áp giá trị yêu cầu trong một bước, G-03/G-01 bật với fixture vượt ngưỡng. Kiểm riêng `preset` với `retouch_recipe` và `manual` trả nguyên yêu cầu.
  - Kiểm chứng: TC-INT-GRD-004, TC-E2E-GRD-004
- **AC-R06-13** (REQ-R06-21, REQ-R06-22)
  - Given 15 profile + `none`, When `resolve` và `defaults_for`, Then giá trị khớp bảng `context-defaults.md` §2 (snapshot); R01 amount = min(smoothing ngữ cảnh, trần level); `street` ⇒ không lớp da tự động; `corporate` ⇒ `max_delta_L` = 4, G-07/G-11 bật; `night_neon` ⇒ G-06 tắt; Given profile hỏng (thiếu `liquify_max_pct.eye`, `liquify_max_pct.face` = 20), Then kẹp về trần tuyệt đối R05/`none`, log `warn`, `info` một lần, không crash.
  - Kiểm chứng: TC-UNIT-GRD-008, TC-UNIT-GRD-009
- **AC-R06-14** (REQ-R06-23)
  - Given SkinMetrics TRS tin cậy 0,4, entropy_ratio 0,6, chroma_var_ratio 0,5, When `ret_get_metrics`, Then `plastic` = 0,525 ± 1e-6, `level` = max level hiệu lực; bốn thanh có giá trị và nhãn chữ đúng ngưỡng ngữ cảnh.
  - Kiểm chứng: TC-UNIT-GRD-010
- **AC-R06-15** (REQ-R06-25)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm, thiếu → "không đủ dữ liệu", không tính đạt), When áp mặc định level 1–3 và ngữ cảnh `wedding`, `graduation`, `corporate`, `prewedding`, Then chênh tỉ lệ bật G-01/G-02/G-05/G-12 ≤ 5 điểm % (báo cáo so mục tiêu 3, CI95 bootstrap); G-06 trên ảnh gốc cân trắng đúng ≤ 5 % tổng, chênh ≤ 5 điểm %.
  - Kiểm chứng: TC-GOLD-GRD-001
- **AC-R06-16** (REQ-R06-27)
  - Given log `trace` + proxy đếm mạng, When phiên 30 phút với cảnh báo/hành động, Then 0 byte mạng; log chỉ có mã luật/mức/số lượng.
  - Kiểm chứng: TC-INT-GRD-005
- **AC-R06-17** (REQ-R06-28)
  - Given bộ BAP (≥ 60 chân dung) với 6 ngữ cảnh chính, When `ret_apply_auto` theo `defaults_for(ctx)`, Then ≥ 95 % ảnh không có cảnh báo vàng/đỏ; ảnh có cảnh báo được liệt kê trong báo cáo verification kèm lý do.
  - Kiểm chứng: TC-GOLD-GRD-002

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| `evaluate` (≤ 16 mặt, mọi luật) | ≤ 1 ms CPU Tier B (p95) | criterion | TC-PERF-GRD-001 |
| Thả control → cảnh báo hiển thị | ≤ 300 ms (gồm debounce số đo 150 ms) | E2E timestamp | TC-PERF-GRD-001 |
| Ảnh hưởng frame preview | p95 tăng ≤ 0,5 ms | bench có/không R06 | TC-PERF-GRD-001 |
| `skin_line_dev_deg` (mỗi mặt, từ preview) | ≤ 0,5 ms | criterion | TC-PERF-GRD-001 |
| RAM | ≤ 2 MB (trạng thái cảnh báo, ngữ cảnh) | đo heap | TC-PERF-GRD-001 |
| Thẩm mỹ | mặc định ngữ cảnh: ≥ 95 % ảnh BAP không vàng/đỏ; bias tỉ lệ cảnh báo ≤ 5 điểm % | BAP, bias | TC-GOLD-GRD-001, TC-GOLD-GRD-002 |

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Hành vi hiển thị
- Vị trí: biểu tượng trạng thái trên panel Retouch + danh sách cảnh báo (theo mặt, mặt chọn được bằng click) + toast cho cảnh báo mới (tối đa 1 toast/lần thả; luật khác gộp "và 2 cảnh báo khác").
- Mức: `info` (xanh dương, chữ "Thông tin"), `yellow` (vàng, "Ranh giới"), `red` (đỏ, "Quá tay"); biểu tượng khác nhau cho từng mức.
- Mỗi thẻ cảnh báo: thông điệp (`messageKey`), số đo vs ngưỡng ("Mắt to 12,1 % — ngưỡng ngữ cảnh Cưới 5 %"), nút hành động, "Tại sao?" (guide), "Bỏ qua".
- Auto-limit: thông báo `common.guard.limit.notice` liệt kê tham số bị giữ lại + "Áp đủ mức"; giữ trong bộ nhớ phiên cho tới khi hết hiệu lực; tổng kết sync dùng `SyncReport.limited` của U08.
### 6.2 i18n & tooltip
- **Tool-leaf (DEC-007):** `retouch.guard.<rule>.{label, tooltip_short, tooltip_long, guide_anchor}` với `<rule>` ∈ {g01 … g13}. Nút `retouch.guard.{natural, restore_texture, reduce_to_limit, protect_lines, why, dismiss, apply_full}` có cùng 4 trường.
- **Chuỗi:** `common.warning.guard_<rule>` (message ICU, F05); `common.guard.severity.{info, yellow, red}`; `common.guard.meter.{skin, shape, color, features, natural, borderline, overdone, unavailable}`; `common.guard.limit.{notice, reason_level_cap, reason_context_cap, reason_liquify_cap}`; `common.guard.info_context_invalid`; `common.history.guard_{natural,restore_texture,reduce_to_limit,protect_lines,apply_full}` (P13).
- **Thông điệp gốc** lấy từ 09_BEAUTY §8 (vi/en), chuyển placeholder sang ICU: `common.warning.guard_g03` nhận số `{x}` đã làm tròn một chữ số và định dạng theo locale; `common.warning.guard_g04` dùng `{part}` (nhãn từ `common.guard.part.{jaw,nose,mouth,face}`).
- **Guide:** `09-preset-va-ngu-canh#canh-bao-lam-dep` (thêm heading tường minh `{#canh-bao-lam-dep}` ở cả hai chương vi/en trong T-R06-09 — giải thích từng G-xx, số đo, cách giảm) và `#ngu-canh`.
### 6.3 Rào chắn & A11y
- Không chặn; không âm thầm sửa; giải thích mọi giới hạn (Concept §5 nguyên tắc 5).
- A11y: aria-live, focus không bị cướp khi toast hiện, Esc đóng toast, danh sách cảnh báo điều khiển được bằng bàn phím.

## 7. Dữ liệu & hợp đồng
- `contracts/guardrail-rules.md` — bảng luật hình thức (điều kiện, mức, ngưỡng, nguồn), trễ, hành động, nguồn `limit`, định nghĩa `skin_line_dev_deg`, `plastic`, thanh panel.
- `contracts/context-defaults.md` — schema phần retouch/guardrail của Context Profile, bảng 15 + `none`, ánh xạ sang mặc định R01–R05, quy tắc kẹp/dự phòng.
- `contracts/guardrail_types.rs` — `GuardInputs`, `ResolvedContext`, `Rule`, `Severity`, `Warning`, `Action`, `LimitSource`, `LimitReport`, trait `GuardrailEngine`.
- `contracts/ipc-guardrails.md` — `guard_list`, `guard_action`, `guard_dismiss`, các sự kiện `dev://guard-*`, `limit` nội bộ và vòng đời trạng thái trong phiên.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** R01 (`SkinMetrics`, TRS, `level_defaults`, khôi phục kết cấu), R02/R03 (trường SkinMetrics, mặc định level), R04 (`FeatureMetrics`, `AUTO_CAP`), R05 (`LiquifyMetrics`, `scale_to_caps`, `LEVEL_CAPS`), M04 (`face_skin` cho vectorscope), P02/P13 (N15, tham số và lịch sử một bước), F05 (i18n ICU), P02/L03 (`/effects/grain/amount` cho G-11), L04 (dữ liệu/UI ngữ cảnh), L01/U08 (gọi `limit`).
- **Rủi ro:** (1) quá nhiều cảnh báo gây "mù cảnh báo" → gộp toast, hoãn khi kéo, trễ, mặc định không vượt (REQ-R06-28); (2) ngưỡng `[ƯỚC LƯỢNG]` → BAP beta hiệu chỉnh, dữ liệu đổi qua L04; (3) G-06 vectorscope dễ báo nhầm với ánh sáng màu/da sẫm → tỉ lệ G-06 kiểm thử công bằng; (4) chưa có số đo thực từ R01–R05/L04 và bộ ảnh Monk/BAP có release; đo ở T-R06-10 trước phát hành. Nếu ngưỡng cần đổi ngoài miền hợp đồng, mở CHG.

## 9. Câu hỏi mở (đã chốt tại Gate S1/S2)
- [x] Q1 — G-01 dùng TRS < 0,9 × TRS_min theo DEC-071/088 hoặc smoothing > min(70; 1,3 × mức mặc định ngữ cảnh) khi mức mặc định > 0 (ngược lại > 70). DEC-088 thay mốc TRS < 40 % của BR-011; không dùng phép đo variance song song.
- [x] Q2 — G-03 đỏ khi > 12 % theo DEC-083. Mốc > 15 % không đạt được vì trần tuyệt đối R05 là 15 %.
- [x] Q3 — Giữ G-04 gộp hàm/mũi/miệng và dịch chuyển tổng theo đề xuất, dùng hai thước đo DEC-080. Vàng theo REQ-R06-06 (FR-105); đỏ theo 09_BEAUTY §3.2 và BR-012.
- [x] Q4 — Bật G-12 và G-13 ở mức vàng cho v1 theo Concept Q-13 đã chốt tại Gate G0 (điều kiện DEC-084). G-12 dùng số đo R04; G-13 dùng hình học R05 theo DEC-081. Embedding, mức đỏ G-13 và mức info bổ sung của G-12 hoãn sau v1.
- [x] Q5 — Giữ DEC-089: `graduation` và `aodai` level 1 (BR-009), `prewedding` level 2 (BR-010). Smoothing gốc graduation 25, lượng áp tối đa 20 theo trần R01 level 1.
- [x] Q6 — R06 sở hữu hợp đồng phần retouch/guardrail, phân giải, ngưỡng và auto-limit; L04 sở hữu nội dung 15 profile, loader/UI và dữ liệu ngữ cảnh theo DEC-085. Dùng phân giải nội bộ; chỉnh/tắt luật do người dùng theo ngữ cảnh hoãn sau v1.
- [x] Q7 — Chọn phương án dự phòng chỉ lưu bỏ qua trong EditSession. CHG-006 và P13 đã merge chưa quy định `guard.dismissed`; hoãn lưu bền đến khi có CHG P13 được duyệt.
- [x] Q8 — Dùng 15 id của `context_profiles.json` và giá trị dự phòng `none` theo Concept §2/§6 và DEC-085. FR-128/BR-008 theo dõi ở đợt đồng bộ; không tạo alias "Chân dung ngoài trời".
- [x] Q9 — Ánh xạ `skin_retouch_level` từ nguồn nghiên cứu; suy ra ΔL* và bật/tắt theo bảng hợp đồng, lấy mặc định R04 từ bảng level R04. L04 có thể cung cấp trường chính thức theo cùng hợp đồng; v1 không cần sửa JSON nguồn.
- [x] Q10 — Giữ G-10 ≥ 10 ảnh đủ điều kiện, G-11 grain > 10, G-06 chroma ≥ 0,02 và biên trễ theo hợp đồng. Đo trên bộ Monk/BAP ở T-R06-10; chỉnh ngưỡng đã khóa qua CHG nếu kết quả yêu cầu.
- [x] Q11 — Chốt `09-preset-va-ngu-canh#canh-bao-lam-dep` theo đề xuất. T-R06-09 thêm heading ở cả tệp vi/en và cập nhật mục lục để kiểm anchor trên hướng dẫn thật.
