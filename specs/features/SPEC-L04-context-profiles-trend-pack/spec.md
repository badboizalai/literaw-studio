---
id: SPEC-L04
title: "Context Profiles — dữ liệu 15 ngữ cảnh chụp (mặc định tone, mức retouch, trần liquify, ngưỡng guardrail, preset khuyến nghị), UI chọn ngữ cảnh + 'Áp ngữ cảnh', profile tùy chỉnh, gợi ý preset có lý do; trend pack `trend-2026-1` ≥ 30 preset VN/CN có nguồn, qua cổng Concept §4.4 (BAP rút gọn)"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: PM (A) · Trend Curator (R — nội dung profile + pack, nguồn) · UX (R — selector, gợi ý, onboarding) · Tech Lead (C — dữ liệu/IPC) · Imaging Lead (C — cổng máy, BAP) · Content/i18n (C) · Legal (C — tên, nguồn, đạo đức)
refs:
  fr: [FR-126, FR-128, FR-129, FR-131, FR-132]
  us: [US-041, US-047, US-066]
  nfr: [NFR-046, NFR-055, NFR-056, NFR-057, NFR-058]
  br: [BR-008, BR-009, BR-010, BR-013, BR-014, BR-036]
  imp: [IMP-TRD-001, IMP-TRD-002, IMP-RET-011, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-031, DEC-037, DEC-076]
  risk: [RISK-006, RISK-011, RISK-017]
  blk: [BLK-002]
  depends: [SPEC-L01, SPEC-R06, SPEC-R01, SPEC-R03, SPEC-L03, SPEC-P05, SPEC-M03, SPEC-P13, SPEC-F05]
  consumers: [SPEC-U03, SPEC-U08, SPEC-U09]
---
# SPEC-L04 — Context Profiles + trend pack

> Thuật ngữ: Concept Clarity §2 (**Context Profile** = bộ mặc định + giới hạn theo tình huống; **Guardrail** = cảnh báo không chặn), §4.3 (BAP), §4.4 (**chuẩn trend preset**: (1) nguồn hoặc "nội bộ", (2) `context` + `avoid_context`, (3) `skin_protect` + BAP rút gọn, (4) `amount_default` ≤ 100, (5) tên vi/en + tooltip, (6) license asset). Hiến chương 5 (i18n), 6 (tooltip), 7 (mặc định an toàn, không ép chuẩn đẹp), 9.3 (không thương hiệu bên thứ ba), 1 (offline). Quyết định: **DEC-076** (preset tông da qua R03, nhãn trung tính, không "trắng"/"kiểu Douyin"), **DEC-031** (công bằng theo Monk), **DEC-037** (mục tiêu da), **DEC-010/007** (tooltip/key). Dữ liệu nguồn: `06-research/context_profiles.json` (15 id), `presets_vn.json` (21), `presets_cn.json` (10), `07_TREND_VIETNAM`, `08_TREND_CHINA`, `09_BEAUTY_STANDARDS_CONTEXT` (G-01..G-11), `11_VERIFIED_PARAMETERS`. Preset: **SPEC-L01** (định dạng, Amount, pack, `retouch_recipe`). Guardrail và phân giải phần retouch: **SPEC-R06** (`contracts/context-defaults.md` — R06 sở hữu schema phần `retouch`/guardrail và logic `resolve`; L04 sở hữu tệp dữ liệu, phần tone/preset, UI, profile tùy chỉnh, gợi ý — DEC đề xuất L-18).

## 1. Bối cảnh & mục tiêu
Người dùng VN/CN chỉnh theo **ngữ cảnh**: ảnh kỷ yếu cần da tự nhiên "giống bạn thật", ảnh cưới cần ấm/thanh lịch, ảnh CCCD không được làm đẹp rõ rệt, ảnh đường phố không retouch da (09_BEAUTY). Một mức "đẹp" cho mọi ảnh là nguyên nhân chính của ảnh "da nhựa" và mặt giống nhau (RISK-017). Context Profile biến kiến thức đó thành **dữ liệu**: chọn ngữ cảnh ⇒ mặc định retouch, trần liquify, ngưỡng cảnh báo, gợi ý tone và preset phù hợp (FR-128, BR-008). Trend pack đưa look đang thịnh hành (Tone kem, Hàn pastel, 日系, 胶片, 美拉德…) vào sản phẩm **có kiểm chứng** (§4.4) để không vi phạm rào chắn da (US-041, RISK-006, RISK-011 cập nhật bằng dữ liệu).

Mục tiêu đo được: 15 profile hợp lệ; chọn profile không bao giờ đổi ảnh khi chưa bấm áp; ≥ 30 preset trend qua cổng máy + BAP rút gọn; gợi ý 3–5 preset có lý do (US-047); người mới hoàn thành "mở → chọn ngữ cảnh → preset → xuất" ≤ 3 phút (NFR-055).

## 2. Phạm vi
- **Trong phạm vi:**
  - Tệp dữ liệu `resources/context/profiles.v1.json` (15 id theo `context_profiles.json`: wedding, prewedding, graduation, corporate, beauty_ad, fashion, street, travel, food, product, newborn, elderly, mens, aodai, night_neon) + JSON Schema `contracts/context_profile.schema.json`; phần `retouch` theo schema R06; phần `tone_defaults`, `presets`, `avoid`, `ui`, `provenance` do L04 định nghĩa.
  - Alias id (`male → mens`, `studio → prewedding`, `co_phuc → aodai`) cho dữ liệu/spec cũ (DEC đề xuất L-14).
  - UI: bộ chọn ngữ cảnh (thanh công cụ + onboarding + hộp xuất lô), thẻ mô tả mục tiêu/tránh, nút **"Áp ngữ cảnh"** (1 entry History), thứ tự preset theo ngữ cảnh, huy hiệu "Hợp/Không hợp".
  - Profile tùy chỉnh (FR-131): nhân bản từ profile hệ thống, chỉnh trong giới hạn, lưu/xuất/nhập `.literaw-context.json`.
  - Gợi ý preset 3–5 có lý do (FR-132) bằng luật xác định trên đặc trưng ảnh (CCT, độ sáng, có mặt, L\* da).
  - Trend pack `trend-2026-1` (`.literaw-pack` theo L01): ≥ 30 preset qua cổng §4.4; danh sách ứng viên + đổi tên + nguồn trong `contracts/trend-pack-manifest.md`; quy trình cổng máy + BAP rút gọn `contracts/bap-lite-protocol.md`; chuyển dữ liệu research sang preset L01 (`SPEC-L01/contracts/amount-rules.md` §research).
  - Key i18n vi/en cho profile, avoid, lý do gợi ý, preset hệ thống, tag; tooltip 4 trường (`contracts/i18n-keys.md`).
- **Ngoài phạm vi (Out of scope):**
  - Đánh giá luật G-01..G-13, hiển thị cảnh báo, "Về mức tự nhiên" — **SPEC-R06** (L04 chỉ cung cấp dữ liệu ngữ cảnh).
  - Profile tông da Fitzpatrick/Monk (FR-130) — spec riêng (R03/R06 liên quan).
  - Tự nhận ngữ cảnh bằng mô hình AI phân loại cảnh (`context.profile.auto_detect` chỉ dùng luật §REQ-L04-14 ở v1; ML để sau).
  - Chợ preset trực tuyến, tải pack từ mạng, cập nhật pack tự động (Hiến chương 1; pack cài từ tệp).
  - Preset gắn tên người nổi tiếng, studio, thương hiệu phim/máy/app (Hiến chương 9.3).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L04-01 | Ubiquitous | Hệ thống SHALL nạp 15 Context Profile từ `resources/context/profiles.v1.json` hợp lệ theo `contracts/context_profile.schema.json`; id đúng 15 giá trị của `context_profiles.json`; dữ liệu là nguồn duy nhất (không hardcode giá trị profile trong code) để Trend Curator cập nhật không đổi code. | FR-128, BR-008, RISK-011 |
| REQ-L04-02 | Ubiquitous | Mỗi profile SHALL có: `id`, `name_key`, `goal_key`, `avoid[]` (key), `retouch` (schema R06: `retouch_level_default`, `default_smoothing_pct`, `liquify_max_pct{face,eye,body}`, `grain_level`, `max_delta_L`, `guard_rules`, `guard_overrides`), `tone_defaults{contrast_delta, saturation_delta, warmth_delta}`, `presets{recommended[3..5], avoid_tags[], skin_protect_min}`, `ui{icon, order}`, `provenance{source, confidence}`; giá trị khởi tạo SHALL lấy từ `context_profiles.json` trừ các ngoại lệ có ghi DEC (REQ-L04-03). | FR-128, `context_profiles.json` |
| REQ-L04-03 | Ubiquitous | Khi `context_profiles.json` mâu thuẫn quy tắc nghiệp vụ, BR SHALL thắng và ngoại lệ ghi trong `provenance.overrides[]`: `graduation` và `aodai` `retouch_level_default = 1` (BR-009 "mức Nhẹ"; JSON = 2) — DEC đề xuất L-15; `corporate` `max_delta_L = 4` (global_skin_targets); `prewedding` giữ level 3 chờ PO (BR-010 "Vừa" — §9 Q3). | BR-009, BR-010, `context_profiles.json` |
| REQ-L04-04 | Event | WHEN người dùng chọn một ngữ cảnh cho ảnh (hoặc cho lô ảnh đang chọn), hệ thống SHALL ghi `meta.context_id` vào sidecar (CHG P13 đề xuất), cập nhật ngữ cảnh phiên để R06 phân giải ngưỡng (`ResolvedContext`), đổi thứ tự/huy hiệu preset, và SHALL KHÔNG đổi bất kỳ tham số ảnh nào (params bit-identical, không entry History params). | FR-128, BR-014, DEC đề xuất L-16 |
| REQ-L04-05 | Event | WHEN người dùng bấm **"Áp ngữ cảnh"**, hệ thống SHALL tạo **một** entry History (`label_key = history.context_apply`, `label_params{context_id}`) gồm: (a) tone delta cộng vào giá trị hiện tại: `tone.contrast += contrast_delta`, `saturation += saturation_delta`, WB tương đối `temp_mired_delta = −6·warmth_delta` [ƯỚC LƯỢNG] (L01 REQ-L01-13), kẹp theo schema; (b) nếu người dùng tích "kèm preset" (mặc định tắt) — áp preset khuyến nghị đầu tiên với `amount_default`; (c) nếu tích "kèm làm đẹp tự động" (mặc định tắt) — gọi `ret_apply_auto` với `defaults_for(ctx)` của R06. | FR-128 "đặt giá trị mặc định", BR-014 |
| REQ-L04-06 | Unwanted | IF profile có `retouch_level_default = 0` (street, food, product) THEN "Áp ngữ cảnh" SHALL không tạo lớp retouch nào kể cả khi tích "kèm làm đẹp", và preset khuyến nghị SHALL không có `retouch_recipe`. | 09_BEAUTY (street "retouch da" là điều cần tránh) |
| REQ-L04-07 | Ubiquitous | Với ngữ cảnh `corporate`, dữ liệu SHALL đặt `max_delta_L = 4`, `liquify_max_pct = 0/0/0`, `grain_level = 0`, `guard_rules{G07: true, G11: true}`, và preset khuyến nghị SHALL không chứa `look.lut_id`, `effects.grain.amount > 0` hay `retouch_recipe.skin_tone`; tự áp tông da (R03 `skin_tone`) SHALL bị tắt. | 09_BEAUTY G-07, G-11, BR-013 |
| REQ-L04-08 | Ubiquitous | Với `night_neon`, dữ liệu SHALL tắt G-06 (`guard_rules{G06: false}`, cast màu cố ý); preset có tag `intentional_cast` SHALL được miễn G-06 ở mọi ngữ cảnh (R06 đọc tag). | 09_BEAUTY G-06 ngoại lệ |
| REQ-L04-09 | Ubiquitous | Trần trong profile SHALL là **giới hạn kẹp cho nguồn tự động** (auto, preset, sync — theo định nghĩa nguồn tự động của SPEC-R06) và **ngưỡng cảnh báo** cho thao tác tay; hệ thống SHALL không chặn người dùng kéo vượt (BR-014). | BR-014, FR-129 |
| REQ-L04-10 | Unwanted | IF dữ liệu profile thiếu trường/ngoài khoảng/id lạ THEN hệ thống SHALL áp quy tắc kẹp/dự phòng của R06 (`context-defaults.md` §4) cho phần `retouch`, và cho phần L04: tone delta kẹp ±20, `recommended` lọc bỏ preset không tồn tại, thiếu hết ⇒ danh sách rỗng; ghi log `warn`; không crash. Profile bị gỡ khỏi dữ liệu mới SHALL rơi về `none` cho ảnh có `meta.context_id` đó (giữ id trong sidecar). | Hiến chương 12 |
| REQ-L04-11 | Optional | WHERE người dùng tạo profile tùy chỉnh (FR-131), hệ thống SHALL nhân bản profile gốc, cho chỉnh `tone_defaults`, `retouch.default_smoothing_pct`, `retouch.liquify_max_pct`, `retouch.max_delta_L`, `guard_rules`, `presets.recommended` trong khoảng schema (trần tuyệt đối R05 cho liquify), lưu `%APPDATA%/LiteRAW/context/user/<id>.literaw-context.json` (id `u_` + 12 hex), xuất/nhập tệp đó (≤ 64 KiB, validate như REQ-L04-10, không chứa đường dẫn). | FR-131 |
| REQ-L04-12 | Ubiquitous | Thư viện preset SHALL sắp theo ngữ cảnh hiện hành: preset trong `recommended` lên đầu (theo thứ tự dữ liệu), rồi preset có `context ∋ id`, rồi còn lại; preset có `avoid_context ∋ id` SHALL hiển thị huy hiệu chữ "Không hợp ngữ cảnh này" (không ẩn); preset chưa qua §4.4 SHALL có nhãn "Thử nghiệm". | BR-036, FR-132 |
| REQ-L04-13 | Unwanted | IF người dùng áp preset có `avoid_context ∋` ngữ cảnh hiện hành THEN hệ thống SHALL hiện toast thông tin không chặn (`context.warning.preset_avoid`) kèm lý do từ `avoid_key` của preset. | BR-036, BR-014 |
| REQ-L04-14 | Optional | WHERE gợi ý preset bật (FR-132, v1), hệ thống SHALL chọn 3–5 preset bằng luật xác định trên đặc trưng ảnh (từ L3 + metadata): CCT as-shot < 4 500 K ⇒ "trong nhà/ánh vàng"; Y trung vị < 0,05 ⇒ "ảnh đêm"; có ≥ 1 mặt (M03) ⇒ "chân dung"; L\* da trung vị (vùng da M03) ⇒ "da sáng/da trung bình/da sẫm" (chỉ để loại preset `avoid_context` liên quan, không gán nhãn cho người dùng ngoài lý do); mỗi gợi ý có ≥ 1 lý do key `preset.suggest.reason.*`; cùng ảnh ⇒ cùng gợi ý; ≤ 50 ms sau khi đặc trưng có. | FR-132, US-047 |
| REQ-L04-15 | Ubiquitous | Gợi ý và nhận diện ngữ cảnh SHALL chạy cục bộ, không lưu đặc trưng khuôn mặt/da vào sidecar hay log; lý do hiển thị SHALL trung tính, không đánh giá ngoại hình ("da sẫm" chỉ dùng như lý do loại preset, câu chữ duyệt bởi Content). | NFR-046, Hiến chương 1, 7 |
| REQ-L04-16 | Ubiquitous | Trend pack `trend-2026-1` SHALL chứa ≥ 30 preset **đã qua** cổng §4.4 (REQ-L04-17..19), chọn từ ≥ 36 ứng viên trong `contracts/trend-pack-manifest.md` (31 preset research + ứng viên bổ sung từ 07/08_TREND); preset không qua SHALL không vào pack (có thể vào nhóm "Thử nghiệm" ngoài pack khi PO duyệt, nhãn `preset.badge.experimental`). | FR-126, US-041, IMP-TRD-001, BR-036 |
| REQ-L04-17 | Ubiquitous | Mỗi preset pack SHALL có: `provenance{source ∈ {research_vn, research_cn, internal}, refs[] (mã nguồn trong 07/08/11 hoặc "nội bộ"), verified_from_source, unsourced_fields[], curator, date}`; `context[]` và `avoid_context[]` dùng **id profile** (tag research như `cafe`, `da-lat` chuyển vào `tags`); `skin_protect` ≥ `presets.skin_protect_min` của mọi ngữ cảnh trong `context` (mặc định ≥ 40); `amount_default` ≤ 100; tên + tooltip 4 trường vi/en; asset (LUT/texture) có license ghi rõ hoặc không có asset. | Concept §4.4 (1)–(6), BR-036, Hiến chương 8 |
| REQ-L04-18 | Ubiquitous | Cổng máy (pre-gate) SHALL chạy mỗi ứng viên trên bộ TRD-SET (≥ 40 chân dung Monk 3–8, gồm 4 nhóm Monk DEC-031, + 10 ảnh không người) ở Amount = `amount_default` và 150: Δh_ab da trung bình mỗi mặt ≤ 8° (BR-013), ≥ 90 % mặt có hue Lab da trong [42°, 55°] **hoặc** không lệch thêm khỏi khoảng so với gốc, ΔL\* da ≤ 8 (≤ 4 nếu `context ∋ corporate`), không NaN/clip mới > 0,5 % pixel da, chênh lệch tỉ lệ đạt giữa các nhóm Monk ≤ 5 điểm %; preset tag `intentional_cast` miễn tiêu chí hue (vẫn kiểm ΔL\*, Monk). | Concept §4.4 (3), BR-013, DEC-031, DEC-037 |
| REQ-L04-19 | Ubiquitous | Ứng viên qua cổng máy SHALL qua **BAP rút gọn** (`contracts/bap-lite-protocol.md`): ≥ 10 người đánh giá (≥ 3 photographer, ≥ 3 người dùng phổ thông, ≥ 2 người ≥ 40 tuổi), ≥ 10 ảnh Monk 3–8 trong ngữ cảnh của preset, biến thể {gốc, default, 150} mù thứ tự; đạt khi: "phù hợp ngữ cảnh" trung bình ≥ 3,5/5, "da tự nhiên" ≥ (điểm gốc − 0,3), default thắng 150 ở ≥ 60 % cặp, không nhóm Monk nào thấp hơn trung bình > 0,5 điểm. | Concept §4.3, §4.4 (3), DEC-031 |
| REQ-L04-20 | Ubiquitous | Tên/tooltip preset và profile SHALL trung tính, không chứa từ "trắng" nói về da ("trắng da", "làm trắng", "trắng sáng"; "đen trắng" cho ảnh đơn sắc được phép), tên app/nền tảng (Douyin, TikTok, Instagram), thương hiệu phim/máy (Kodak, Portra, Fuji…), tên người (王家卫…); preset làm sáng/đổi tông da (冷白皮, 奶油肌) SHALL thực hiện qua `retouch_recipe.skin_tone` (R03, DEC-076) với tên tông ("Da sáng lạnh trong", "Da kem ấm"), không qua LUT/HSL toàn ảnh; CI SHALL quét key vi/en/zh với danh sách từ cấm. | DEC-076, Hiến chương 9.3, 7 |
| REQ-L04-21 | Ubiquitous | Mọi chuỗi SHALL qua key vi/en (`context.profile.<id>.{label,tooltip_short,tooltip_long,guide_anchor}`, `context.goal.<id>`, `context.avoid.<id>.<n>`, `preset.builtin.<key>.*`, `preset.tag.*`, `preset.suggest.reason.*`, `context.apply.*`, `context.custom.*`, `context.warning.*`, `preset.badge.experimental`, `preset.badge.context_fit/context_avoid`); UI chịu +40 % độ dài. | NFR-056, NFR-057, NFR-058, DEC-007, DEC-010 |
| REQ-L04-22 | Event | WHEN người dùng mở ứng dụng lần đầu, onboarding SHALL hỏi "Bạn hay chụp gì?" (chọn ≤ 3 ngữ cảnh, bỏ qua được) và đặt ngữ cảnh mặc định cho ảnh mới; thay đổi được trong Cài đặt. | NFR-055, US-047 |
| REQ-L04-23 | Ubiquitous | Cập nhật profile/pack SHALL chỉ là cập nhật dữ liệu (tệp JSON/pack có `data_version`), có test snapshot + cổng §4.4 tự động cho preset; tăng `data_version` không đổi pixel ảnh cũ (áp ngữ cảnh/preset đã ghi trong History là giá trị tuyệt đối). | RISK-011, IMP-TRD-002 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L04-01** (REQ-L04-01, 02, 03)
  - Given `profiles.v1.json`, When validate schema + so với `context_profiles.json`, Then đúng 15 id, mọi trường bắt buộc có, giá trị trùng JSON trừ ngoại lệ trong `provenance.overrides` (graduation/aodai level 1, corporate ΔL\* 4); alias `male`, `studio`, `co_phuc` phân giải đúng; mỗi profile có 3–5 preset khuyến nghị tồn tại trong pack.
  - Kiểm chứng: TC-UNIT-CTX-001, TC-UNIT-CTX-002
- **AC-L04-02** (REQ-L04-04, 05, 06)
  - Given ảnh đã chỉnh, When chọn "Kỷ yếu", Then `params_hash` không đổi, không entry History params, `meta.context_id = graduation`, preset kỷ yếu lên đầu; When bấm "Áp ngữ cảnh" (không tích kèm), Then đúng 1 entry History, `tone.contrast`/`saturation`/WB đổi đúng delta (saturation +5); Undo một lần trả lại đúng; Given `street` + tích "kèm làm đẹp", Then không lớp retouch.
  - Kiểm chứng: TC-INT-CTX-001, TC-INT-CTX-002
- **AC-L04-03** (REQ-L04-07, 08, 09)
  - Given ngữ cảnh `corporate`, When `ret_apply_auto` qua "Áp ngữ cảnh", Then không lớp R03 `skin_tone`, liquify 0, R06 nhận `max_delta_L = 4`, G-07/G-11 bật; preset khuyến nghị không có LUT/grain; Given `night_neon` + preset `intentional_cast`, Then không cảnh báo G-06; Given thao tác tay vượt trần, Then chỉ có cảnh báo (không chặn).
  - Kiểm chứng: TC-INT-CTX-003
- **AC-L04-04** (REQ-L04-10, 23)
  - Given profile hỏng (thiếu `tone_defaults`, `contrast_delta = 80`, preset khuyến nghị không tồn tại, id lạ), When nạp, Then kẹp/lọc theo quy tắc, log `warn`, không crash; Given ảnh có `meta.context_id = old_id` đã bị gỡ, Then dùng `none` và giữ id; tăng `data_version` ⇒ ảnh cũ render bit-identical.
  - Kiểm chứng: TC-UNIT-CTX-003, TC-UNIT-CTX-004
- **AC-L04-05** (REQ-L04-11)
  - Given profile `wedding`, When nhân bản, đổi smoothing 40, liquify face 20, lưu, xuất, nhập trên máy khác, Then liquify face bị kẹp về trần tuyệt đối R05 (6) kèm báo, tệp ≤ 64 KiB không đường dẫn, nhập lại cho profile tương đương; tệp nhập hỏng ⇒ `E_INVALID_ARG` với key.
  - Kiểm chứng: TC-INT-CTX-004
- **AC-L04-06** (REQ-L04-12, 13)
  - Given ngữ cảnh `graduation`, When mở thư viện, Then thứ tự = recommended → context khớp → còn lại; preset `avoid_context ∋ graduation` có huy hiệu chữ; When áp preset đó, Then toast thông tin không chặn có lý do; preset thử nghiệm có nhãn.
  - Kiểm chứng: TC-E2E-CTX-001
- **AC-L04-07** (REQ-L04-14, 15)
  - Given 5 ảnh mẫu (trong nhà 3 200 K có mặt, đêm, phong cảnh không người, chân dung nắng, món ăn), When bật gợi ý, Then mỗi ảnh 3–5 gợi ý, mỗi gợi ý ≥ 1 lý do đúng luật, gợi ý lặp lại giống hệt, ≤ 50 ms; sidecar/log không chứa đặc trưng da/mặt; chuỗi lý do qua duyệt Content.
  - Kiểm chứng: TC-UNIT-CTX-005, TC-INT-CTX-005
- **AC-L04-08** (REQ-L04-16, 17)
  - Given pack `trend-2026-1`, When chạy kiểm tra pack, Then ≥ 30 preset, mọi preset có provenance đủ trường, `context`/`avoid_context` chỉ chứa id profile, `skin_protect` ≥ min, `amount_default` ≤ 100, key vi/en đủ 4 trường, asset có license; mọi preset có bản ghi "đã qua" cổng máy và BAP trong `testdata/trend/gate_report.json`.
  - Kiểm chứng: TC-UNIT-TRD-001
- **AC-L04-09** (REQ-L04-18)
  - Given TRD-SET và mọi ứng viên, When chạy cổng máy ở `amount_default` và 150, Then báo cáo theo preset × nhóm Monk; preset đạt ⇔ mọi tiêu chí REQ-L04-18; snapshot báo cáo được lưu và golden các preset đạt ở Amount mặc định trên 10 ảnh chuẩn.
  - Kiểm chứng: TC-GOLD-TRD-001
- **AC-L04-10** (REQ-L04-19)
  - Given các ứng viên qua cổng máy, When chạy BAP rút gọn theo giao thức, Then bảng điểm lưu (ẩn danh), ≥ 30 preset đạt; preset trượt ghi lý do và không vào pack.
  - Kiểm chứng: TC-E2E-TRD-001
- **AC-L04-11** (REQ-L04-20, 21)
  - Given mọi key `context.*`, `preset.builtin.*`, `preset.tag.*` vi/en, When chạy `pnpm i18n:check` + quét từ cấm, Then 0 vi phạm, parity vi/en, tooltip ngắn ≤ 80 ký tự; preset 冷白皮/奶油肌 chỉ đổi da qua `retouch_recipe.skin_tone`; pseudo-locale +40 % không cắt chữ.
  - Kiểm chứng: TC-UNIT-CTX-006, TC-E2E-CTX-002
- **AC-L04-12** (REQ-L04-22, 05)
  - Given người dùng mới (n ≥ 10), When onboarding chọn "Kỷ yếu", mở ảnh, chọn preset gợi ý, xuất, Then hoàn thành ≤ 3 phút (trung vị) và ngữ cảnh mặc định đúng cho ảnh mới; bỏ qua onboarding ⇒ ngữ cảnh `none`.
  - Kiểm chứng: TC-E2E-CTX-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Nạp + validate 15 profile | ≤ 10 ms | criterion |
| Đổi ngữ cảnh → thứ tự preset cập nhật | ≤ 100 ms p95 (2 000 preset) | e2e |
| "Áp ngữ cảnh" (không kèm retouch) → frame | trong ngân sách preset L01 (NFR-004) | e2e |
| Gợi ý preset | ≤ 50 ms sau đặc trưng | criterion |
| Cổng máy 1 preset × 50 ảnh × 2 Amount | ≤ 5 phút CI (Tier B) | CI log |
| Người mới "mở → ngữ cảnh → preset → xuất" | ≤ 3 phút trung vị (NFR-055) | usability |

## 6. UX, i18n, tooltip, hướng dẫn
- Bộ chọn ngữ cảnh: thanh công cụ Develop (dropdown có icon + tên, key có sẵn `context.profile.select`), thẻ tóm tắt khi mở: mục tiêu (`context.goal.<id>`), "Tránh" (`context.avoid.<id>.<n>`), mức làm đẹp mặc định (chữ: Không/Nhẹ/Vừa/Mạnh), nút "Áp ngữ cảnh" + 2 ô tích "kèm preset gợi ý", "kèm làm đẹp tự động" (mặc định tắt) — tooltip giải thích "Chọn ngữ cảnh không đổi ảnh".
- Gợi ý (v1): dải 3–5 thẻ preset trên đầu thư viện, mỗi thẻ có dòng lý do ("Vì ảnh trong nhà, ánh vàng").
- Profile tùy chỉnh: Cài đặt → Ngữ cảnh → Nhân bản/Chỉnh/Xuất/Nhập; slider có giới hạn hiển thị.
- Key có sẵn: `context.profile.{select,auto_detect}`, `common.warning.preset_strong`. Key mới: `contracts/i18n-keys.md` (đủ danh sách, mẫu vi/en cho 15 profile).
- Guide: `09-preset-va-ngu-canh#ngu-canh`, `#trend-pack`, `#goi-y`, `#ngu-canh-tuy-chinh`; mỗi profile có `guide_anchor` riêng (`#ngu-canh-<id>`).

## 7. Dữ liệu & hợp đồng
- `contracts/context_profile.schema.json` — schema profile v1 (phần `retouch` tham chiếu R06 `context-defaults.md` §1).
- `contracts/context_profile_types.rs` — `ContextProfile`, `ToneDefaults`, `PresetRecs`, `ContextId` (+ alias), `CustomProfile`, `SuggestReason`, `Suggestion`.
- `contracts/profiles-catalog.md` — bảng 15 profile (giá trị khởi tạo, ngoại lệ, preset khuyến nghị).
- `contracts/trend-pack-manifest.md` — ứng viên, đổi tên, nguồn, ngữ cảnh, trạng thái cổng.
- `contracts/bap-lite-protocol.md` — cổng máy + BAP rút gọn.
- `contracts/i18n-keys.md` — danh sách key và mẫu.
- IPC (tauri-specta, lỗi DEC-011): `ctx_list() → [ContextSummary]`, `ctx_get(id)`, `ctx_set_for_images(ids[], context_id|null)`, `ctx_apply(session, opts{with_preset, with_retouch}) → HistoryEntryId`, `ctx_custom_{create,update,delete,export,import}`, `ctx_suggest(session) → [Suggestion]`; sự kiện `ctx://changed`.

## 8. Rủi ro & phụ thuộc
- RISK-017 (chuẩn đẹp đồng nhất/da nhựa) — mặc định nhẹ, cổng §4.4, Monk; RISK-006 (preset khác kỳ vọng) — BAP; RISK-011 (trend đổi nhanh) — cập nhật dữ liệu; BLK-002 (bộ ảnh BAP có đồng ý sử dụng) — cần trước AC-L04-10.
- Phụ thuộc: L01 (pack, `retouch_recipe`, WB tương đối), R06 (schema retouch, `resolve`, `defaults_for`, G-06 miễn theo tag), R01/R03 (`ret_apply_auto`, `skin_tone`), M03 (mặt, vùng da cho gợi ý), P13 (`meta.context_id` — CHG đề xuất), L03 (grain level → G-11).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — FR-128/BR-008 liệt kê 8 profile (có "Chân dung ngoài trời", "Studio/Ảnh viện", "Cổ phục") khác 15 id `context_profiles.json`. Đề xuất: 15 id là chuẩn; "Studio/Ảnh viện" ⇒ `prewedding`, "Cổ phục" ⇒ `aodai`, "Chân dung ngoài trời" ⇒ không có (thêm id `outdoor_portrait` hay gộp `travel`?) — BA + PO — trước Review (DEC đề xuất L-19)
- [ ] Q2 — `graduation`/`aodai` level: BR-009 "Nhẹ" (1) vs JSON 2 vs SPEC-R06 §2 bảng (theo JSON, R06 Q5). Spec này chọn 1 theo BR; cần chốt chung với R06 — PO + Trend Curator — trước Review
- [ ] Q3 — `prewedding` level 3 (JSON) vs BR-010 Studio "mịn Vừa" (2) — PO — trước Review
- [ ] Q4 — Hệ số `warmth_delta` → mired (−6 mired/đơn vị) là [ƯỚC LƯỢNG]; JSON ghi thang −2..+2 nhưng dữ liệu chỉ 0–1 — Imaging Lead — S7
- [ ] Q5 — `meta.context_id` trong sidecar cần CHG SPEC-P13; hay lưu ở catalog U02? — Tech Lead — trước Review
- [ ] Q6 — Id ngữ cảnh R02/R03 dùng `male` — đề xuất đổi sang `mens` (alias giữ tương thích) qua CHG khi R02/R03 Approved — Trend Curator — S7
- [ ] Q7 — BAP rút gọn cần bộ ảnh có đồng ý (BLK-002) và ngân sách người đánh giá; nếu chưa có ở S7, pack phát hành dạng "Thử nghiệm"? — PM — S7
- [ ] Q8 — Ứng viên nhạy cảm 纯欲风 bị loại khỏi danh sách (đạo đức); 多巴胺 (bão hòa cao) có cho phép với `skin_protect` ≥ 70 không — Trend Curator + Legal — S7
- [ ] Q9 — `vn-tet-aodai-01` được nhắc trong 07_TREND nhưng thiếu trong `presets_vn.json`; cần Curator tạo tham số (nguồn "nội bộ") — Trend Curator — S7
- [ ] Q10 — Ngưỡng "≥ 90 % mặt có hue 42–55°" có công bằng cho da sẫm (Monk 7–8) không; đề xuất tiêu chí "không lệch thêm" thay thế — Imaging Lead + QA — trước Review
