---
id: SPEC-R06
title: "Engine rào chắn thẩm mỹ G-01..G-11 (+ G-12, G-13 đề xuất): luật khai báo đọc SkinMetrics/FeatureMetrics/LiquifyMetrics + ngữ cảnh, cảnh báo không chặn có giải thích (i18n + tooltip), hành động một bước, auto-limit chỉ cho nguồn tự động có báo cáo, mặc định 15 Context Profile cho R01–R05, công bằng Monk"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Trend Curator + UX (C — ngưỡng, văn bản, mặc định ngữ cảnh, BAP) · QA (C — unit từng luật, E2E cảnh báo, bias Monk) · Content (C — thông điệp vi/en) · PO (C — chính sách bỏ qua/tắt)
refs:
  fr: [FR-128, FR-129, FR-130, FR-131, FR-105, FR-100]
  us: [US-066, US-069, US-047]
  nfr: [NFR-004, NFR-034, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-009, BR-010, BR-011, BR-012, BR-013, BR-014]
  imp: [IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-031, DEC-071, DEC-072, DEC-073, DEC-074, DEC-076, DEC-078]
  risk: [RISK-006, RISK-007]
  blk: [BLK-002]
  depends: [SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-R05, SPEC-P02, SPEC-P13, SPEC-F05, SPEC-M04]
  consumers: [SPEC-L01, SPEC-L04, SPEC-U08, SPEC-U03]
---
# SPEC-R06 — Engine rào chắn thẩm mỹ + mặc định Context Profile

> Thuật ngữ: Concept Clarity §2 (**Guardrail** = cảnh báo **không chặn**; **Context Profile** = bộ mặc định + giới hạn theo tình huống, 15 ngữ cảnh), §4.1–4.2 (TRS, liquify %, ngưỡng level, G-01/G-02), §4.3 BAP, §5 (nguyên tắc 3 "tự nhiên trước", 5 "giải thích được"). Hiến chương 5–6 (i18n, tooltip), 7.1 (mặc định dưới ngưỡng; mức mạnh do người dùng chủ động), 7.2 (ngữ cảnh), 7.3, 7.4. Quyết định: **DEC-071** (TRS; G-01 < 0,9 × TRS_min, G-02 < 0,15), **DEC-076** (ΔL* da ≤ +6, ≤ +4 doanh nghiệp, mặt–cổ), DEC-031/072 (bias), DEC-073 (đo Lab D50), DEC-074, DEC-078, DEC-007/010/011. Nguồn luật: `09_BEAUTY_STANDARDS_CONTEXT.md` §8 (bảng G-01..G-11, thông điệp vi/en), §3.2, §4, §4.1, §5; BR-011..BR-014; `05_RETOUCH_ENGINE.md` §7 (plastic score, panel "Mức độ chỉnh sửa"); `context_profiles.json` (15 ngữ cảnh). Số đo đầu vào: `SPEC-R01/contracts/skin-common.md` §5 (`SkinMetrics`, R01–R03), `SPEC-R04/contracts/feature-color-math.md` §6 (`FeatureMetrics`), `SPEC-R05/contracts/liquify-models.md` §4 (`LiquifyMetrics`). Luật chi tiết: `contracts/guardrail-rules.md`; mặc định ngữ cảnh: `contracts/context-defaults.md`.
>
> **Clean-room:** engine là logic nghiệp vụ dự án tự đặc tả từ tài liệu nội bộ trên; không tham chiếu mã/ngưỡng của sản phẩm bên thứ ba.

## 1. Bối cảnh & mục tiêu
Mọi tính năng làm đẹp của R01–R05 xuất **số đo** nhưng không tự cảnh báo. R06 là nơi duy nhất biến số đo + ngữ cảnh chụp thành **cảnh báo không chặn, có giải thích** (FR-129, US-066, US-069, BR-011..014): mỗi luật G-xx là một hàm thuần, xác định, kiểm thử được từng luật; mỗi cảnh báo có thông điệp i18n, tooltip 4 trường, nút "Tại sao?" tới sổ hướng dẫn và hành động một bước ("Về mức tự nhiên", "Khôi phục kết cấu", "Giảm về ngưỡng"). R06 **không bao giờ âm thầm sửa** lựa chọn của người dùng: chỉnh tay chỉ bị giới hạn bởi trần tuyệt đối nằm sẵn trong thuật toán R04/R05 (hiển thị); R06 chỉ áp **auto-limit** cho các nguồn tự động (1-click, preset, đồng bộ) và luôn báo cáo những gì đã giữ lại kèm "Áp đủ mức". R06 cũng sở hữu **phân giải Context Profile** → mặc định/ngưỡng cho R01–R05 (dữ liệu và UI ngữ cảnh thuộc SPEC-L04).

Người hưởng lợi: photographer cưới (cảnh báo trước khi da nhựa/méo — US-066, US-069), retoucher ảnh viện (biết vì sao, sửa một chạm), người chụp kỷ yếu/doanh nghiệp (ngữ cảnh đặt mặc định đúng — US-047, BR-009), mọi tông da (ngưỡng tương đối, kiểm thử công bằng).

## 2. Phạm vi
- **Trong phạm vi:**
  - `GuardrailEngine`: bảng luật khai báo G-01..G-11 (+ G-12 "Răng/mắt quá trắng" và G-13 "Mất nét đặc trưng" sau cờ, chờ DEC), đánh giá thuần theo mặt/ảnh, mức `info`/`yellow`/`red`, trễ (hysteresis), debounce, hoãn khi đang kéo.
  - Đối tượng cảnh báo (key i18n, tham số ICU, tooltip, guide anchor, giá trị/ngưỡng, `face_ref`, hành động) + IPC `guard_*` + sự kiện.
  - Hành động: Về mức tự nhiên, Khôi phục kết cấu, Giảm về ngưỡng, Bật giữ đường thẳng, Tại sao?, Bỏ qua, Tắt cho ngữ cảnh — mỗi hành động sửa tham số là **một bước lịch sử** có xem trước thay đổi.
  - `limit()` cho nguồn tự động (`auto`, `preset`, `sync`, `natural`) với `LimitReport` + "Áp đủ mức".
  - Phân giải Context Profile (15 + `none`) → `ResolvedContext` (level, smoothing, trần liquify mặt/mắt/thân, ΔL* tối đa, grain, luật bật/tắt, ngưỡng ghi đè) và bảng mặc định cho R01–R05.
  - Panel "Mức độ chỉnh sửa" (thanh Da / Hình dạng / Màu / Mắt–răng, có nhãn chữ) + `plastic`, `level` trong `ret_get_metrics`.
  - Số đo `skin_line_dev_deg` (vectorscope) cho G-06.
  - Kiểm thử: unit từng luật (biên ngưỡng, trễ), E2E cảnh báo/hành động, công bằng Monk (tỉ lệ cảnh báo).
- **Ngoài phạm vi (Out of scope):**
  - Tính TRS/SkinMetrics (R01–R03), FeatureMetrics (R04), LiquifyMetrics/`scale_to_caps` (R05).
  - Nội dung 15 profile, UI chọn ngữ cảnh, tự nhận ngữ cảnh, profile tùy chỉnh lưu/xuất (FR-131), gợi ý preset (FR-132) — **SPEC-L04**; R06 chỉ đọc dữ liệu đã phân giải và cung cấp API ghi đè ngưỡng.
  - Áp preset/Amount (SPEC-L01), hàng đợi batch/sync (SPEC-U08) — R06 chỉ cung cấp `limit()` và luật G-10 theo sự kiện.
  - Ghi metadata "ảnh đã chỉnh" khi export (G-09 chỉ gợi ý; SPEC-P12).
  - Gắn nhãn pháp lý theo thị trường (chỉ thông tin, không tư vấn).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R06-01 | Ubiquitous | `GuardrailEngine::evaluate(inputs, ctx, state)` SHALL là hàm thuần, xác định (cùng đầu vào ⇒ cùng danh sách cảnh báo, thứ tự ổn định theo mức, mã luật, `face_id`), đánh giá bảng luật khai báo trong `contracts/guardrail-rules.md` cho từng mặt và cho ảnh. | FR-129, IMP-RET-010, NFR-034 |
| REQ-R06-02 | Ubiquitous | Đầu vào SHALL gồm `SkinMetrics` (R01–R03), `FeatureMetrics` (R04), `LiquifyMetrics` (R05) theo `face_ref`, số đo ảnh (`skin_line_dev_deg` mỗi mặt, tham số grain của SPEC-L03, `image_line_bend_*`), sự kiện batch và `ResolvedContext`; số đo thiếu (tính năng chưa dùng/chưa có) SHALL làm luật liên quan bỏ qua, không lỗi. | skin-common.md §8, NFR-064 |
| REQ-R06-03 | Ubiquitous | **G-01** (vàng) SHALL bật cho mặt khi (`trs_reliable` ∧ TRS < 0,9 × TRS_min(L_ref)) ∨ `smoothing_pct` > T_s, với TRS_min theo level 0–3 = {1,00; 0,75; 0,55; 0,40}, L_ref = max(1, level ngữ cảnh) (không ngữ cảnh: max(1, `level_effective`)), T_s = min(70; 1,3 × `default_smoothing_pct` ngữ cảnh) nếu ngữ cảnh có smoothing > 0, ngược lại 70. | DEC-071, BR-011, 09_BEAUTY §8, Concept §4.2 |
| REQ-R06-04 | Ubiquitous | **G-02** (đỏ) SHALL bật khi `trs_reliable` ∧ TRS < 0,15 và SHALL thay thế G-01 của cùng mặt. | DEC-071, 09_BEAUTY §8 |
| REQ-R06-05 | Ubiquitous | **G-03** (mắt) SHALL bật vàng khi abs(`eye_pct`) lớn nhất > T_y = min(10; trần mắt ngữ cảnh) (trần ngữ cảnh 0 ⇒ T_y = 0,5; không ngữ cảnh ⇒ 5) và đỏ khi > T_r = 12 `[ƯỚC LƯỢNG]`, với tham số `{x}` = phần trăm làm tròn 1 chữ số. | 09_BEAUTY §3.2, §8, FR-105, US-069 |
| REQ-R06-06 | Ubiquitous | **G-04** (hình dạng mặt) SHALL bật đỏ khi abs(`jaw_pct`) > 8 ∨ abs(`nose_width_pct`) > 10 ∨ abs(`mouth_pct`) > 10 ∨ `disp_max_pct` > 6, và vàng khi `disp_max_pct` > trần mặt ngữ cảnh T_f (0 ⇒ 0,5; không ngữ cảnh ⇒ trần level Concept §4.2) ∨ abs(`jaw_pct`) > 4 ∨ abs(`nose_width_pct`) > 5 ∨ abs(`mouth_pct`) > 5; tham số `{part}` = bộ phận vượt nhiều nhất (tỉ lệ so ngưỡng). | 09_BEAUTY §3.2, §8, BR-012, FR-105 |
| REQ-R06-07 | Ubiquitous | **G-05** (vàng) SHALL bật khi ΔL* trung bình da mặt > T_L (8; hoặc `max_delta_L` ngữ cảnh, = 4 với `corporate`) ∨ (ΔE00 mặt–cổ sau > 4 ∧ tăng so với trước > 0,5); chỉ dùng đại lượng **tương đối** so với ảnh trước retouch (không ngưỡng L* tuyệt đối của da). | 09_BEAUTY §2.5, §4.1, §8, DEC-076, BR-013 |
| REQ-R06-08 | Ubiquitous | **G-06** (vàng) SHALL bật khi `skin_line_dev_deg` > 12 với `skin_line_dev_deg` = khoảng cách góc tới 123° của góc vectorscope `atan2(Cr, Cb)` của màu da trung bình (mask `face_skin`) trên ảnh hiển thị preview (sRGB, Y'CbCr BT.709), bỏ qua khi chroma vectorscope < 0,02, khi `tone_preset` ≠ `keep` (preset cố ý) hoặc ngữ cảnh tắt G-06 (`night_neon`). | 09_BEAUTY §2.2, §8, FR-130 |
| REQ-R06-09 | Ubiquitous | **G-07** (vàng) SHALL bật khi ngữ cảnh = `corporate` ∧ (∃ mặt có `level_effective` ≥ 2 ∨ liquify `active` với `disp_max_pct` > 0,5 hoặc abs(`eye_pct`) > 0,5). | 09_BEAUTY §4 (#4), §8 |
| REQ-R06-10 | Ubiquitous | **G-08** (vàng) SHALL bật khi `line_bend_count` > 0 của bất kỳ mặt nào hoặc `image_line_bend_count` > 0 (độ cong > max(2 px; 0,4 % độ dài) ở độ phân giải export, SPEC-R05). | 09_BEAUTY §3.2, §8, FR-105 |
| REQ-R06-11 | Ubiquitous | **G-09** (thông tin) SHALL bật một lần mỗi ảnh khi ngữ cảnh ∈ {`beauty_ad`, `fashion`} ∧ (abs(`eye_pct`) > 5 ∨ abs(`jaw_pct`) > 4 ∨ abs(`nose_width_pct`) > 5 ∨ abs(`mouth_pct`) > 5 ∨ `disp_max_pct` > 3), thông điệp trung tính, không khẳng định nghĩa vụ pháp lý. | 09_BEAUTY §5, §8 |
| REQ-R06-12 | Event | WHEN một thao tác batch (đồng bộ, preset hàng loạt, 1-click hàng loạt) áp retouch level hiệu lực ≥ 2 cho ≥ 10 ảnh `[ƯỚC LƯỢNG]` trong ngữ cảnh `graduation`, hệ thống SHALL phát **G-10** (thông tin) trong kết quả thao tác đó. | 09_BEAUTY §4 (#3), §8 |
| REQ-R06-13 | Ubiquitous | **G-11** (thông tin) SHALL bật khi ngữ cảnh = `corporate` ∧ lượng grain (SPEC-L03) > 10 `[ƯỚC LƯỢNG]`. | 09_BEAUTY §8 |
| REQ-R06-14 | Optional | WHERE cờ `guard_g12` bật (chờ DEC), **G-12** (vàng) SHALL bật khi L* trung bình răng sau > 90 ∨ L* trung bình lòng trắng sau > 90 ∨ `iris_contrast_ratio` < 0,9; WHERE cờ `guard_g13` bật, **G-13** SHALL bật vàng khi `id_drift` > trần level (0,015/0,025/0,035) ∨ `asym_pct` > 2 ∨ `embed_sim` < 0,90 và đỏ khi `limited` ∋ `identity`. | FR-100, FR-129, Concept §4.1 trục D, 05_RETOUCH §7 |
| REQ-R06-15 | Ubiquitous | Mọi cảnh báo SHALL không chặn (thao tác, lưu, export vẫn tiếp tục) và R06 SHALL không sửa bất kỳ tham số nào nếu không có hành động rõ ràng của người dùng hoặc lời gọi `limit()` từ nguồn tự động. | BR-014, Concept §2 Guardrail, Constitution 7.1 |
| REQ-R06-16 | Ubiquitous | Mỗi cảnh báo SHALL mang `{rule, severity, face_ref?, metric, value, threshold, message_key, params, actions[]}`, trong đó `message_key` = `retouch.guard.<rule>.message` (ICU tên, REQ-F05-06) và key `retouch.guard.<rule>.{label, tooltip_short, tooltip_long, guide_anchor}` (DEC-007) SHALL tồn tại ở vi và en; tooltip dài SHALL nêu số đo, ngưỡng của ngữ cảnh hiện tại và cách giảm. | Constitution 5–6, DEC-007, DEC-010, REQ-F05-06 |
| REQ-R06-17 | Event | WHEN người dùng chọn một hành động sửa tham số (bảng hành động `guardrail-rules.md` §4), hệ thống SHALL hiển thị trước danh sách thay đổi (tham số: cũ → mới), rồi áp toàn bộ trong **một** bước lịch sử có nhãn i18n, và đánh giá lại luật sau khi áp. | FR-129, US-066, BR-014 |
| REQ-R06-18 | State | WHILE người dùng đang kéo một control (pointer/phím giữ), hệ thống SHALL cập nhật panel "Mức độ chỉnh sửa" theo số đo mới nhất nhưng SHALL hoãn hiện/ẩn thông báo cảnh báo tới 150 ms sau khi thả; cảnh báo đang hiện SHALL chỉ tắt khi số đo trở về dưới ngưỡng trừ biên trễ (`guardrail-rules.md` §2). | NFR-004, 05_RETOUCH §7 |
| REQ-R06-19 | Event | WHEN người dùng chọn "Bỏ qua" một cảnh báo, hệ thống SHALL ẩn cảnh báo đó cho (ảnh, luật, `face_ref`) và lưu lựa chọn (đề xuất: mục `guard.dismissed` trong sidecar), hiện lại chỉ khi mức tăng (vàng → đỏ); WHEN người dùng tắt một luật cho ngữ cảnh, hệ thống SHALL ghi vào ghi đè ngữ cảnh (SPEC-L04) và không đánh giá luật đó trong ngữ cảnh ấy. | BR-014, FR-131 |
| REQ-R06-20 | Event | WHEN một nguồn tự động (`auto` = 1-click, `preset` = áp preset/Amount, `sync` = đồng bộ/batch, `natural` = hành động "Về mức tự nhiên") đề xuất tham số retouch, hệ thống SHALL giới hạn chúng theo `ResolvedContext` (trần level/ngữ cảnh của R01, R03, R04 và `scale_to_caps` của R05), trả `LimitReport` liệt kê từng tham số bị giữ lại (yêu cầu, áp dụng, lý do i18n) và, nếu khác rỗng, hiển thị thông báo kèm hành động "Áp đủ mức" (áp giá trị yêu cầu như chỉnh tay, một bước lịch sử); nguồn `manual` SHALL không bị giới hạn. | Constitution 7.1, Concept §5 nguyên tắc 5, BR-014, FR-128 |
| REQ-R06-21 | Ubiquitous | Hệ thống SHALL phân giải Context Profile theo `contracts/context-defaults.md`: 15 id của `context_profiles.json` + `none`, thành `ResolvedContext` {`retouch_level`, `smoothing_pct`, `liquify_max_pct` {face, eye, body}, `max_delta_L`, `grain_level`, luật bật/tắt, ngưỡng ghi đè}, và cung cấp `defaults_for(ctx)` cho `ret_apply_auto` của R01–R04 (R05: chỉ trần, không mặc định khác 0). | FR-128, BR-008, BR-009, BR-010, Concept §2 Context Profile |
| REQ-R06-22 | Unwanted | IF dữ liệu Context Profile thiếu trường, sai kiểu hoặc ngoài khoảng (vd. trần liquify vượt trần tuyệt đối R05) THEN hệ thống SHALL kẹp về khoảng hợp lệ hoặc dùng giá trị của `none`, ghi log cấp `warn` (không dữ liệu ảnh) và hiển thị `info` một lần; không crash. | Constitution 12.1 |
| REQ-R06-23 | Event | WHEN `ret_get_metrics` được gọi hoặc số đo đổi, hệ thống SHALL tính `plastic` = clamp(0,5·(1 − TRS) + 0,25·(1 − `entropy_ratio`) + 0,25·(1 − `chroma_var_ratio`); 0; 1), `level` = max `level_effective` các mặt, và giá trị bốn thanh panel (tỉ số số đo / ngưỡng ngữ cảnh) kèm nhãn chữ "Tự nhiên / Ranh giới / Quá tay". | 05_RETOUCH §7, IMP-RET-010 |
| REQ-R06-24 | Ubiquitous | `evaluate` SHALL ≤ 1 ms cho ảnh ≤ 16 mặt (CPU Tier B); cảnh báo SHALL hiện ≤ 300 ms sau khi thả control (gồm debounce số đo 150 ms); R06 SHALL không thêm thời gian vào frame preview. | NFR-004, DEC-023 |
| REQ-R06-25 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (4 nhóm, `skin-common.md` §7): ở mặc định mỗi level và ngữ cảnh chính, chênh tỉ lệ bật G-01/G-02/G-05/G-12 giữa các nhóm SHALL ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu); tỉ lệ G-06 trên chân dung đã cân trắng đúng chưa chỉnh SHALL ≤ 5 % tổng và chênh giữa nhóm ≤ 5 điểm %. | DEC-031, DEC-072, Constitution 7.4 |
| REQ-R06-26 | Ubiquitous | Thông báo cảnh báo SHALL được công bố cho trình đọc màn hình (aria-live polite; đỏ = assertive), có biểu tượng + chữ (không chỉ màu), mọi hành động truy cập được bằng bàn phím; văn bản SHALL trung tính, không gắn tông da/khuôn mặt với "đẹp/xấu". | Constitution 11, NFR-051, NFR-054, 09_BEAUTY §2.3 |
| REQ-R06-27 | Ubiquitous | Cảnh báo, lựa chọn bỏ qua và số đo SHALL chỉ ở cục bộ; log chỉ chứa mã luật, mức, số lượng; không toạ độ, không số đo màu da, không đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |
| REQ-R06-28 | Ubiquitous | Ở mặc định của mọi Context Profile (`ret_apply_auto` theo `defaults_for(ctx)`), bộ BAP SHALL không bật luật vàng/đỏ nào trên ≥ 95 % ảnh (mặc định "không bao giờ vượt ngưỡng mềm" — 05_RETOUCH §7). | Constitution 7.1, Concept §4.3, IMP-RET-011 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R06-01** (REQ-R06-01, REQ-R06-02)
  - Given cùng `GuardInputs` + ngữ cảnh, When `evaluate` 1000 lần (đa luồng), Then danh sách cảnh báo giống hệt và thứ tự ổn định; Given thiếu `LiquifyMetrics`, Then G-03/G-04/G-08 không bật, không lỗi.
  - Kiểm chứng: TC-UNIT-GRD-001
- **AC-R06-02** (REQ-R06-03, REQ-R06-04)
  - Given ngữ cảnh `wedding` (level 2, smoothing 35), When TRS = 0,50 / 0,49 / 0,14 và `smoothing_pct` = 45 / 46 (TRS 0,8), Then G-01 tắt ở 0,50 (≥ 0,495), bật ở 0,49; G-02 (thay G-01) ở 0,14; G-01 bật khi smoothing 46 (> 45,5), tắt ở 45; `trs_reliable = false` chỉ xét smoothing; không ngữ cảnh: smoothing 71 bật, 70 tắt.
  - Kiểm chứng: TC-UNIT-GRD-002
- **AC-R06-03** (REQ-R06-05, REQ-R06-06)
  - Given `wedding` (face 4, eye 5), When `eye_pct` 5,0/5,1/12,1, Then tắt/vàng/đỏ với `{x}` = "5.1"/"12.1" theo locale; When `disp_max_pct` 4,1, `jaw_pct` −8,2, `nose_width_pct` −10,5, Then G-04 vàng/đỏ/đỏ, `{part}` đúng; `corporate` (eye 0): `eye_pct` 0,6 ⇒ vàng.
  - Kiểm chứng: TC-UNIT-GRD-003
- **AC-R06-04** (REQ-R06-07, REQ-R06-08)
  - Given ΔL* da +8,1 (bật), +4,1 trong `corporate` (bật), mặt–cổ trước 4,6 / sau 4,8 (không bật — tăng ≤ 0,5) và trước 3,5 / sau 4,2 (bật); When vectorscope da 136° (lệch 13°) với `tone_preset` = keep ⇒ G-06 bật; cùng màu với preset `cool` hoặc ngữ cảnh `night_neon` ⇒ không; ảnh trắng đen (chroma < 0,02) ⇒ không.
  - Kiểm chứng: TC-UNIT-GRD-004
- **AC-R06-05** (REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-13)
  - Given `corporate` + mặt level hiệu lực 2 ⇒ G-07; `corporate` + grain 11 ⇒ G-11; `beauty_ad` + `eye_pct` 6 ⇒ G-09 đúng một lần/ảnh; `line_bend_count` = 1 ⇒ G-08; cùng số đo ở `wedding` ⇒ chỉ G-08 (và G-03 nếu vượt).
  - Kiểm chứng: TC-UNIT-GRD-005
- **AC-R06-06** (REQ-R06-12)
  - Given ngữ cảnh `graduation`, When đồng bộ level 2 sang 12 ảnh, Then kết quả thao tác chứa G-10 (thông tin) đúng một lần; sang 9 ảnh hoặc level 1 ⇒ không.
  - Kiểm chứng: TC-INT-GRD-001
- **AC-R06-07** (REQ-R06-14)
  - Given cờ `guard_g12`/`guard_g13` tắt, Then không bao giờ phát G-12/G-13; Given bật, When L* răng sau 90,5 ⇒ G-12; `id_drift` 0,03 ở level 2 ⇒ G-13 vàng; `limited ∋ identity` ⇒ G-13 đỏ.
  - Kiểm chứng: TC-UNIT-GRD-006
- **AC-R06-08** (REQ-R06-15, REQ-R06-17)
  - Given mọi luật đang bật đỏ, When export và lưu, Then hoàn tất bình thường; tham số không đổi khi không có hành động; When chọn "Về mức tự nhiên" cho G-01 trong `wedding` (amount 62, texture 40), Then xem trước hiển thị "Mịn da 62 → 35, Giữ kết cấu 40 → 70", sau áp lịch sử +1 bước, G-01 tắt; "Giảm về ngưỡng" cho G-03 đưa `eye_pct` ≤ T_y qua `scale_to_caps`.
  - Kiểm chứng: TC-INT-GRD-002, TC-E2E-GRD-001
- **AC-R06-09** (REQ-R06-16, REQ-R06-26)
  - Given locale vi và en, When CI i18n + tooltip lint, Then mọi luật có đủ `label, tooltip_short, tooltip_long, guide_anchor, message`, placeholder ICU khớp giữa locale, tooltip ngắn ≤ 80 ký tự; NVDA đọc thông báo (aria-live), đỏ được đọc ngay; mọi hành động đạt bằng Tab/Enter; cảnh báo có biểu tượng + chữ.
  - Kiểm chứng: TC-E2E-GRD-002, TC-UNIT-GRD-007
- **AC-R06-10** (REQ-R06-18, REQ-R06-24)
  - Given kéo slider mịn da qua ngưỡng G-01 và lại, When đang giữ chuột, Then panel cập nhật mỗi lần số đo đổi, không toast; thả chuột ⇒ toast ≤ 300 ms; TRS dao động quanh ngưỡng ± 0,01 không làm cảnh báo nhấp nháy (trễ 0,02); `evaluate` 16 mặt ≤ 1 ms; frame preview không tăng (so với tắt R06, chênh p95 ≤ 0,5 ms).
  - Kiểm chứng: TC-E2E-GRD-003, TC-PERF-GRD-001
- **AC-R06-11** (REQ-R06-19)
  - Given G-01 vàng đã "Bỏ qua", When kéo thêm (vẫn vàng), Then không hiện lại; mở lại ảnh ⇒ không hiện; khi chuyển G-02 đỏ ⇒ hiện; tắt G-05 cho ngữ cảnh `fashion` ⇒ G-05 không đánh giá trong `fashion` nhưng vẫn ở `wedding`.
  - Kiểm chứng: TC-INT-GRD-003
- **AC-R06-12** (REQ-R06-20)
  - Given ngữ cảnh `graduation` (face 3, eye 4) và preset có liquify eye 60 (≈ 9 %) + mịn da amount 50, When áp preset (nguồn `preset`), Then tham số được giữ ở eye ≤ 4 %, amount ≤ 25 (trần ngữ cảnh), `LimitReport` liệt kê 2 mục với lý do i18n, thông báo có "Áp đủ mức"; chọn "Áp đủ mức" ⇒ giá trị yêu cầu được áp trong 1 bước, G-03/G-01 bật; chỉnh tay cùng giá trị ⇒ không bị giới hạn, chỉ cảnh báo.
  - Kiểm chứng: TC-INT-GRD-004, TC-E2E-GRD-004
- **AC-R06-13** (REQ-R06-21, REQ-R06-22)
  - Given 15 profile + `none`, When `resolve` và `defaults_for`, Then giá trị khớp bảng `context-defaults.md` §2 (snapshot); R01 amount = min(smoothing ngữ cảnh, trần level); `street` ⇒ không lớp da tự động; `corporate` ⇒ `max_delta_L` = 4, G-07/G-11 bật; `night_neon` ⇒ G-06 tắt; Given profile hỏng (thiếu `liquify_max_pct`, `face` = 20), Then kẹp về trần tuyệt đối R05/`none`, log `warn`, `info` một lần, không crash.
  - Kiểm chứng: TC-UNIT-GRD-008, TC-UNIT-GRD-009
- **AC-R06-14** (REQ-R06-23)
  - Given SkinMetrics TRS 0,4, entropy 0,6, chroma_var 0,5, When `ret_get_metrics`, Then `plastic` = 0,525 ± 1e-6, `level` = max level hiệu lực; bốn thanh có giá trị và nhãn chữ đúng ngưỡng ngữ cảnh.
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
- Mỗi thẻ cảnh báo: thông điệp (`message`), số đo vs ngưỡng ("Mắt to 12,1 % — ngưỡng ngữ cảnh Cưới 5 %"), nút hành động, "Tại sao?" (guide), "Bỏ qua".
- Auto-limit: thông báo `retouch.guard.limit.notice` liệt kê tham số bị giữ lại + "Áp đủ mức"; lưu trong nhật ký panel tới khi đóng.
- Cài đặt: "Hiện cảnh báo làm đẹp" (mặc định bật; U09); tắt theo ngữ cảnh qua L04.
### 6.2 i18n & tooltip
- **Key mới (DEC-007):** với mỗi `<rule>` ∈ {g01 … g11, g12, g13}: `retouch.guard.<rule>.{label, tooltip_short, tooltip_long, guide_anchor, message}`; `retouch.guard.severity.{info, yellow, red}`; `retouch.guard.action.{natural, restore_texture, reduce_to_limit, protect_lines, why, dismiss, disable_for_context, apply_full}`; `retouch.guard.meter.{skin, shape, color, features, natural, borderline, overdone}`; `retouch.guard.limit.{notice, reason_level_cap, reason_context_cap, reason_liquify_cap}`; `retouch.guard.settings.enabled`; `retouch.guard.info_context_invalid`; nhãn lịch sử `history.guard.{natural, restore_texture, reduce_to_limit, protect_lines, apply_full}`.
- **Thông điệp gốc** lấy từ 09_BEAUTY §8 (vi/en), chuyển placeholder sang ICU: `retouch.guard.g03.message` = "Mắt phóng quá {x}% — có thể trông không tự nhiên." / "Eyes enlarged {x}% — may look uncanny."; `g04.message` dùng `{part}` (enum `retouch.guard.part.{jaw, nose, mouth, face}`).
- **Guide:** `09-preset-va-ngu-canh#canh-bao-lam-dep` (anchor mới, đề xuất — giải thích từng G-xx, số đo, cách giảm, vì sao không chặn) và `#ngu-canh`.
### 6.3 Rào chắn & A11y
- Không chặn; không âm thầm sửa; giải thích mọi giới hạn (Concept §5 nguyên tắc 5).
- A11y: aria-live, focus không bị cướp khi toast hiện, Esc đóng toast, phím tắt mở danh sách cảnh báo (U09).

## 7. Dữ liệu & hợp đồng
- `contracts/guardrail-rules.md` — bảng luật hình thức (điều kiện, mức, ngưỡng, nguồn), trễ, hành động, nguồn `limit`, định nghĩa `skin_line_dev_deg`, `plastic`, thanh panel.
- `contracts/context-defaults.md` — schema phần retouch/guardrail của Context Profile, bảng 15 + `none`, ánh xạ sang mặc định R01–R05, quy tắc kẹp/dự phòng.
- `contracts/guardrail_types.rs` — `GuardInputs`, `ResolvedContext`, `Rule`, `Severity`, `Warning`, `Action`, `LimitSource`, `LimitReport`, trait `GuardrailEngine`.
- `contracts/ipc-guardrails.md` — `guard_list`, `guard_action`, `guard_dismiss`, sự kiện `dev://guard-changed`, `limit` nội bộ, mục sidecar `guard.dismissed` (đề xuất).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** R01 (`SkinMetrics`, TRS, `level_defaults`, khôi phục kết cấu), R02/R03 (trường SkinMetrics, mặc định level), R04 (`FeatureMetrics`, `AUTO_CAP`), R05 (`LiquifyMetrics`, `scale_to_caps`, `LEVEL_CAPS`), M04 (`face_skin` cho vectorscope), P02/P13 (lịch sử một bước, sidecar), F05 (i18n ICU), L03 (tham số grain cho G-11), L04 (dữ liệu/UI ngữ cảnh, ghi đè), L01/U08 (gọi `limit`).
- **Rủi ro:** (1) quá nhiều cảnh báo gây "mù cảnh báo" → gộp toast, hoãn khi kéo, trễ, mặc định không vượt (REQ-R06-28); (2) ngưỡng `[ƯỚC LƯỢNG]` → BAP beta hiệu chỉnh, dữ liệu đổi qua L04; (3) G-06 vectorscope dễ báo nhầm với ánh sáng màu/da sẫm → tỉ lệ G-06 kiểm thử công bằng; (4) ranh giới R06/L04 về sở hữu dữ liệu ngữ cảnh (Q6); (5) lưu "Bỏ qua" cần mục sidecar mới (CHG P13, Q7).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Ngưỡng G-01 nhiều nguồn:** DEC-071 (TRS < 0,9 × TRS_min), 09_BEAUTY §8 (smoothing > 1,3 × ngữ cảnh hoặc variance giảm > 70 %), BR-011 (Amount > 70 hoặc TRS < 40 %). Spec: kết hợp DEC-071 + min(70; 1,3 × ngữ cảnh); bỏ "TRS < 40 %" của BR-011 vì DEC-071 thay thế. Cần BA cập nhật BR-011. — BA + PO — trước Review
- [ ] Q2 — **G-03 đỏ 12 % hay 15 %:** 09_BEAUTY §3.2 đề xuất 12, §8 + `context_profiles.json` 15; trần tuyệt đối R05 = 15 % ⇒ đỏ 15 không thể đạt. Spec chọn 12 (DEC đề xuất R6-1). — PO + Trend Curator — S6
- [ ] Q3 — **G-04 mở rộng:** 09_BEAUTY §8 chỉ "V-line/hàm > 8 %"; spec gộp mũi/miệng (09 §3.2 vùng đỏ), `disp_max_pct` > 6 (BR-012) và vàng theo trần ngữ cảnh (FR-105) dưới G-04 "hình dạng mặt". Xác nhận. — PO + UX — S6
- [ ] Q4 — **Luật mới G-12 (whitening, FR-100/FR-129) và G-13 (nhận diện, Concept §4.1 D):** cần DEC mở rộng bộ 11 luật (DEC đề xuất R6-2). Tới khi duyệt: sau cờ, tắt. — PO + Trend Curator — S6
- [x] Q5 — **Ngữ cảnh graduation:** `context_profiles.json` level 2/25 %, 09_BEAUTY "1–2", BR-009 "mức Nhẹ", AC-R01-06 dùng level 1. Spec theo JSON (level 2, smoothing 25 ⇒ R01 amount 25 dưới trần 35) nhưng điều này trái BR-009. Cần chốt (DEC đề xuất R6-3). — Trend Curator + PO — S6 → **Đã chốt DEC-089**: level 1 (BR-009); `aodai` = 1, `prewedding` = 2; `context-defaults.md` §2 đã cập nhật.
- [ ] Q6 — **Ranh giới R06 ↔ L04:** R06 sở hữu schema phần retouch/guardrail + logic phân giải + ngưỡng; L04 sở hữu tệp dữ liệu 15 profile, UI, profile tùy chỉnh, gợi ý preset. Hai spec viết song song — cần Tech Lead xác nhận để tránh trùng (DEC đề xuất R6-4). — Tech Lead — S6
- [ ] Q7 — Lưu "Bỏ qua" vào sidecar (`guard.dismissed`) cần CHG cho SPEC-P13 (gộp CHG-006?). Phương án lùi: chỉ lưu trong phiên. — Tech Lead — S6
- [ ] Q8 — FR-128 liệt kê 8 profile (có "Chân dung ngoài trời" không có trong 15 id của `context_profiles.json`); BR-008 cũng 8. Cần BA đồng bộ danh sách 15. — BA + Trend Curator — S6
- [ ] Q9 — `context_profiles.json` không có trường bật/tắt guardrail, mặc định R04, ΔL* theo ngữ cảnh (chỉ `global_skin_targets`). Spec suy ra trong `context-defaults.md` §2; L04 cần thêm trường chính thức. — Trend Curator + L04 owner — S6
- [ ] Q10 — Ngưỡng `[ƯỚC LƯỢNG]`: G-10 (≥ 10 ảnh), G-11 (grain > 10), G-06 chroma tối thiểu 0,02, trễ; hiệu chỉnh beta. — Trend Curator + QA — Beta
- [ ] Q11 — Guide anchor `09-preset-va-ngu-canh#canh-bao-lam-dep` chưa có trong `06_USER_GUIDE_STRUCTURE.md`; cần Content thêm (i18n-check kiểm anchor). — Content — S6
