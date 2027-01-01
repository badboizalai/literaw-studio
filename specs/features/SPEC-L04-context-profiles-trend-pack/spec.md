---
id: SPEC-L04
title: "Context Profiles v1 — 15 ngữ cảnh, áp có xác nhận và trend pack qua cổng chất lượng"
status: Approved
version: 0.2
owner: PM (A) · Trend Curator (R — nội dung profile + pack, nguồn) · UX (R — selector, gợi ý, onboarding) · Tech Lead (C — dữ liệu/IPC) · Imaging Lead (C — cổng máy, BAP) · Content/i18n (C) · Legal (C — tên, nguồn, đạo đức)
refs:
  fr: [FR-126, FR-128, FR-129, FR-131, FR-132]
  us: [US-041, US-047, US-066]
  nfr: [NFR-046, NFR-055, NFR-056, NFR-057, NFR-058]
  br: [BR-008, BR-009, BR-010, BR-013, BR-014, BR-036]
  imp: [IMP-TRD-001, IMP-TRD-002, IMP-RET-011, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-012, DEC-031, DEC-037, DEC-073, DEC-076, DEC-085, DEC-087, DEC-089, DEC-095, DEC-096, DEC-097, DEC-118, DEC-154, DEC-179]
  risk: [RISK-006, RISK-011, RISK-017]
  blk: [BLK-002]
  depends: [SPEC-F04, SPEC-F05, SPEC-L01, SPEC-L03, SPEC-M03, SPEC-M04, SPEC-P02, SPEC-P04, SPEC-P05, SPEC-P11, SPEC-P13, SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-R06, SPEC-U02, SPEC-U07, SPEC-U09]
  consumers: [SPEC-U03, SPEC-U08, SPEC-U09]
---
# SPEC-L04 — Context Profiles + trend pack

> Thuật ngữ: Concept Clarity §2 (**Context Profile** = bộ mặc định + giới hạn theo tình huống; **Guardrail** = cảnh báo không chặn), §4.3 (BAP), §4.4 (**chuẩn trend preset**: (1) nguồn hoặc "nội bộ", (2) `context` + `avoid_context`, (3) `skin_protect` + BAP rút gọn, (4) `amount_default` ≤ 100, (5) tên vi/en + tooltip, (6) license asset). Hiến chương 5 (i18n), 6 (tooltip), 7 (mặc định an toàn, không ép chuẩn đẹp), 9.3 (không thương hiệu bên thứ ba), 1 (offline). Quyết định: **DEC-076** (preset tông da qua R03, nhãn trung tính, không "trắng"/"kiểu Douyin"), **DEC-031** (công bằng theo Monk), **DEC-037** (mục tiêu da), **DEC-010/007** (tooltip/key). Dữ liệu nguồn: `06-research/context_profiles.json` (15 id), `presets_vn.json` (21), `presets_cn.json` (10), `07_TREND_VIETNAM`, `08_TREND_CHINA`, `09_BEAUTY_STANDARDS_CONTEXT` (G-01..G-11), `11_VERIFIED_PARAMETERS`. Preset: **SPEC-L01** (định dạng, Amount, pack, `retouch_recipe`). Guardrail và phân giải phần retouch: **SPEC-R06** (`contracts/context-defaults.md` — R06 sở hữu schema phần `retouch`/guardrail và logic `resolve`; L04 sở hữu tệp dữ liệu, phần tone/preset và UI ngữ cảnh theo DEC-085).

## 1. Bối cảnh & mục tiêu
Người dùng VN/CN chỉnh theo **ngữ cảnh**: ảnh kỷ yếu cần da tự nhiên "giống bạn thật", ảnh cưới cần ấm/thanh lịch, ảnh CCCD không được làm đẹp rõ rệt, ảnh đường phố không retouch da (09_BEAUTY). Một mức "đẹp" cho mọi ảnh là nguyên nhân chính của ảnh "da nhựa" và mặt giống nhau (RISK-017). Context Profile biến kiến thức đó thành **dữ liệu**: chọn ngữ cảnh ⇒ mặc định retouch, trần liquify, ngưỡng cảnh báo, gợi ý tone và preset phù hợp (FR-128, BR-008). Trend pack đưa look đang thịnh hành (Tone kem, Hàn pastel, 日系, 胶片, 美拉德…) vào sản phẩm **có kiểm chứng** (§4.4) để không vi phạm rào chắn da (US-041, RISK-006, RISK-011 cập nhật bằng dữ liệu).

Mục tiêu đo được: 15 profile hợp lệ; chọn profile giữ nguyên ảnh; xếp preset theo ngữ cảnh đã chọn; phát hành pack với ≥ 30 preset qua cổng máy + BAP rút gọn; người mới hoàn thành "mở → chọn ngữ cảnh → preset → xuất" ≤ 3 phút (NFR-055).

## 2. Phạm vi
- **Trong phạm vi:**
  - `resources/context/profiles.v1.json` chứa đúng 15 id như danh mục hợp đồng, theo schema L04 và phần retouch của R06. Giữ alias đọc `male → mens`, `studio → prewedding`, `co_phuc → aodai` (DEC-097).
  - Bộ chọn ngữ cảnh và thẻ mục tiêu/tránh, nút **"Áp ngữ cảnh"** có hai tuỳ chọn tắt mặc định, thứ tự và huy hiệu preset theo ngữ cảnh. Tái sử dụng danh sách ngữ cảnh gợi ý do onboarding U07 ghi.
  - Pack cục bộ `trend-2026-1.literaw-pack` theo L01, phát hành khi có ≥ 30 preset đạt Concept §4.4. Dữ liệu ứng viên, nguồn và giao thức cổng nằm trong contracts.
  - Key vi/en và tooltip bốn trường theo F05.
- **Ngoài phạm vi (Out of scope):**
  - **Hoãn sau v1:** profile tùy chỉnh (FR-131), gợi ý theo nội dung ảnh/tự nhận ngữ cảnh (FR-132), tuỳ chỉnh ngữ cảnh mặc định riêng trong Cài đặt, và bộ chọn riêng trong hộp xuất lô. Giữ xếp preset theo ngữ cảnh đã chọn trong v1.
  - **Hoãn sau v1:** profile phong cảnh/kiến trúc riêng và thi hành trần chỉnh thân. `travel` là hồ sơ du lịch hiện có.
  - R06 sở hữu đánh giá và hiển thị cảnh báo thẩm mỹ, hành động "Về mức tự nhiên" và phân giải mặc định retouch. Profile tông da Fitzpatrick/Monk thuộc FR-130.
  - Chợ preset trực tuyến, tải/cập nhật pack tự động và preset gắn thương hiệu hoặc tên người nằm ngoài phạm vi.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L04-01 | Ubiquitous | Hệ thống SHALL nạp đúng 15 Context Profile phân biệt từ `resources/context/profiles.v1.json`, theo `contracts/context_profile.schema.json` và DEC-097. Dữ liệu là nguồn duy nhất của giá trị cấu hình; `none` là giá trị phân giải dự phòng. | FR-128, BR-008, RISK-011 |
| REQ-L04-02 | Ubiquitous | Mỗi profile SHALL có `id`, `name_key`, `goal_key`, `avoid[]` (key), `retouch` theo R06, `tone_defaults{contrast_delta, saturation_delta, warmth_delta}`, `presets{recommended, avoid_tags, skin_protect_min}`, `ui{icon, order}`, `provenance{source, confidence}`. Khi phát hành pack, danh mục SHALL có 3–5 đề xuất hợp lệ mỗi ngữ cảnh; runtime chấp nhận 0–5 theo REQ-L04-10. | FR-128, `context_profiles.json` |
| REQ-L04-03 | Ubiquitous | Giá trị SHALL theo snapshot R06 và dữ liệu nghiên cứu đã hiệu chỉnh: `graduation` và `aodai` mức 1 (BR-009), `prewedding` mức 2 (BR-010), `corporate.max_delta_L = 4`. Ghi ngoại lệ có thật so với nguồn hiện hành vào `provenance.overrides[]`. R06 áp trần smoothing theo level khi phân giải. | DEC-087, DEC-089 |
| REQ-L04-04 | Event | WHEN người dùng chọn ngữ cảnh cho ảnh/nhóm ảnh, hệ thống SHALL lưu giá trị chuẩn hoặc null vào `meta.context_id` (P13 v3), cập nhật phiên mở cho R06 và sắp lại preset. `DevelopParams`, `params_hash`, pixel và History SHALL giữ nguyên. | FR-128, BR-014, DEC-095, REQ-P13-23, REQ-P13-39 |
| REQ-L04-05 | Event | WHEN người dùng bấm **"Áp ngữ cảnh"**, hệ thống SHALL cộng delta vào `tone.contrast` và `saturation` hiện tại rồi kẹp theo P02; nếu warmth khác 0, tính WB tương đối từ as-shot với −6 mired/đơn vị, theo plan §2.2. Sau tone, nếu chọn "kèm preset", áp preset khuyến nghị hợp lệ đầu tiên ở `amount_default` với nhóm mặc định L01. Nếu chọn "kèm làm đẹp", dùng mặc định R06 qua đường dựng lớp dùng chung của `ret_apply_auto`. Hai tuỳ chọn mặc định tắt. Commit một patch tuyệt đối với đúng một entry `common.history.context_apply` khi có thay đổi; giữ nguyên trạng thái nếu lỗi hoặc patch rỗng. | FR-128, BR-014, DEC-095, REQ-L01-09, REQ-L01-13 |
| REQ-L04-06 | Unwanted | IF `retouch_level_default = 0` (`street`, `food`, `product`) THEN áp ngữ cảnh SHALL giữ nguyên các lớp retouch hiện có và preset khuyến nghị SHALL thiếu `retouch_recipe`. | 09_BEAUTY |
| REQ-L04-07 | Ubiquitous | Với `corporate`, dữ liệu SHALL dùng `max_delta_L = 4`, `liquify_max_pct = 0/0/0`, `grain_level = 0`, G-07/G-11 bật. Khuyến nghị SHALL loại LUT (`assets.lut` hoặc `params.look.lut_id` có giá trị), `params.effects.grain.amount > 0` và `retouch_recipe.skin_tone` khác `keep`; phần retouch mặc định theo R06, giữ tông và không áp liquify. | 09_BEAUTY G-07/G-11, BR-013, DEC-076 |
| REQ-L04-08 | Ubiquitous | Với `night_neon`, dữ liệu SHALL đặt `guard_rules.G06 = false` theo R06. Tag `intentional_cast` dùng cho ngoại lệ hue của cổng trend theo REQ-L04-18; cảnh báo trong app theo điều kiện SPEC-R06. | REQ-R06-08, DEC-085 |
| REQ-L04-09 | Ubiquitous | Trần ngữ cảnh SHALL giới hạn nguồn tự động và chỉ cảnh báo với thao tác tay theo R06/BR-014. Trần thân ≤ 6 là dữ liệu cho giai đoạn sau v1. | BR-014, FR-129, DEC-085, DEC-118 |
| REQ-L04-10 | Unwanted | IF bản ghi lỗi THEN phần retouch SHALL dự phòng/kẹp theo R06; phần tone thiếu hoặc sai kiểu ⇒ delta 0, contrast/saturation ngoài ±20 và warmth ngoài ±2 ⇒ kẹp. Bỏ id bản ghi lạ và khuyến nghị thiếu, không tương thích hoặc chưa qua cả hai cổng; danh sách có thể rỗng. Id đã lưu đã gỡ/vô hiệu SHALL phân giải thành `none` và giữ nguyên trong sidecar. Log `warn` theo trường/lý do tĩnh, không crash. | Hiến chương 12, REQ-P13-40 |
| REQ-L04-11 | Optional | **Hoãn sau v1** — WHERE v1 đang chạy, hệ thống SHALL chỉ cung cấp profile hệ thống; nhân bản, chỉnh, lưu, xuất và nhập profile tùy chỉnh chờ sau v1. | FR-131 |
| REQ-L04-12 | Ubiquitous | Thư viện preset SHALL sắp theo ngữ cảnh hiện hành: khuyến nghị hợp lệ theo thứ tự dữ liệu, preset có `context` khớp, rồi phần còn lại. Giữ thứ tự L01 trong mỗi nhóm còn lại. Hiện huy hiệu chữ "Không hợp" nếu `avoid_context` khớp (ưu tiên hơn "Hợp"), và nhãn "Thử nghiệm" nếu `provenance.experimental` của preset hiện có là true. | BR-036, FR-128 |
| REQ-L04-13 | Unwanted | IF người dùng áp thành công preset có `avoid_context` khớp THEN hệ thống SHALL hiện toast không chặn với tên ngữ cảnh và lý do cục bộ theo hợp đồng i18n. | BR-036, BR-014 |
| REQ-L04-14 | Optional | **Hoãn sau v1** — WHERE v1 đang chạy, thư viện SHALL xếp theo ngữ cảnh chọn tay theo REQ-L04-12; gợi ý theo nội dung ảnh và tự nhận ngữ cảnh chờ sau v1. | FR-132, US-047 |
| REQ-L04-15 | Ubiquitous | Xếp preset theo ngữ cảnh SHALL chạy cục bộ trên metadata của preset và ngữ cảnh ảnh; đặc trưng mặt/da không phải đầu vào của luồng này. Số đo thử nghiệm trend dùng bộ ảnh có đồng ý, theo giao thức BAP. | NFR-046, Hiến chương 1, 7 |
| REQ-L04-16 | Ubiquitous | Pack `trend-2026-1` SHALL chứa ≥ 30 preset qua cổng máy và BAP rút gọn từ danh mục ứng viên. Khi thiếu kết quả, thiếu bộ ảnh có đồng ý hoặc chưa đủ 30 preset đạt, SHALL hoãn phát hành pack; selector và thư viện cục bộ vẫn dùng được. | FR-126, US-041, IMP-TRD-001, Concept §4.4 |
| REQ-L04-17 | Ubiquitous | Mỗi preset pack SHALL dùng `PresetFile` L01, provenance `research` có nguồn hoặc `internal`, `context[]` và `avoid_context[]` là id chuẩn, `skin_protect` nguyên ≥ 40 và ≥ mức tối thiểu cao nhất của các ngữ cảnh gắn, `amount_default ≤ 100`, tên/mô tả vi/en và tooltip bốn trường. Chỉ LUT `.cube` có giấy phép theo L01 được đóng gói. | Concept §4.4, BR-036, Hiến chương 8 |
| REQ-L04-18 | Ubiquitous | Cổng máy SHALL chạy TRD-SET (≥ 40 chân dung Monk 3–8 và 10 ảnh không người) ở Amount mặc định và 150. Theo hợp đồng BAP, mỗi mặt SHALL có Δh trung bình tuyệt đối ≤ 8° và khoảng cách hue Lab D50 tới [42°, 55°] không tăng, ΔL* tuyệt đối ≤ 8 (≤ 4 nếu có `corporate`), clip da mới ≤ 0,5 %, NaN/Inf = 0, chênh tỷ lệ mặt đạt giữa nhóm Monk ≤ 5 điểm %. Tag `intentional_cast` chỉ miễn hai tiêu chí hue. | Concept §4.4, BR-013, DEC-031, DEC-037, DEC-073 |
| REQ-L04-19 | Ubiquitous | Ứng viên qua cổng máy SHALL qua BAP rút gọn theo hợp đồng: ≥ 10 người đánh giá (≥ 3 photographer, ≥ 3 người dùng phổ thông, ≥ 2 người ≥ 40 tuổi); ≥ 10 ảnh Monk 3–8 phù hợp với ngữ cảnh; biến thể {gốc, default, 150} mù thứ tự. Đạt khi phù hợp ≥ 3,5/5; da tự nhiên ≥ điểm gốc − 0,3; default thắng 150 ≥ 60 % cặp; không nhóm Monk nào thấp hơn trung bình > 0,5 điểm. | Concept §4.3–4.4, DEC-031 |
| REQ-L04-20 | Ubiquitous | Tên/tooltip SHALL trung tính theo DEC-076/096 và bộ từ cấm của hợp đồng i18n. Preset đổi tông da chỉ thực hiện qua `retouch_recipe.skin_tone` (R03) với opt-in L01; tên research chỉ ở hồ sơ nguồn nội bộ. CI SHALL quét nội dung xuất bản vi/en và zh nếu có. | DEC-076, DEC-096, Hiến chương 7, 9.3 |
| REQ-L04-21 | Ubiquitous | Tên, mô tả, tooltip và thông báo SHALL theo key vi/en và cấu trúc schema F05 trong hợp đồng i18n. Văn bản tên/mô tả của preset trong pack tuân kiểu `PresetName::Text` của L01. UI SHALL chịu +40 % độ dài và điều khiển được bằng bàn phím. | NFR-056, NFR-057, NFR-058, DEC-007, DEC-010 |
| REQ-L04-22 | Event | WHEN mở ảnh mới chưa có sidecar, hệ thống SHALL dùng id hợp lệ đầu tiên trong `settings.context.suggested_profiles` do U07 ghi (alias được chuẩn hóa), hoặc `none` nếu rỗng/bỏ qua. Ảnh có sidecar ưu tiên `meta.context_id` kể cả null. Chỉ thao tác chọn ngữ cảnh mới ghi id vào sidecar. | NFR-055, US-047, REQ-U07-08 |
| REQ-L04-23 | Ubiquitous | Cập nhật nội dung SHALL tăng `data_version` của profiles hoặc `version` của pack L01, kiểm snapshot và kiểm bằng chứng cổng §4.4. Các giá trị đã áp được lưu tuyệt đối, nên ảnh cũ giữ nguyên khi nội dung thay đổi. | RISK-011, IMP-TRD-002 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L04-01** (REQ-L04-01, 02, 03)
  - Given danh mục, When validate và so với research/R06, Then đúng 15 id duy nhất, đúng mức 1/1/2 và corporate 4 ΔL*, đủ trường và alias chuẩn. Với pack sẵn sàng phát hành, mỗi hồ sơ có 3–5 id khuyến nghị trỏ tới preset đủ điều kiện.
  - Kiểm chứng: TC-UNIT-CTX-001, TC-UNIT-CTX-002
- **AC-L04-02** (REQ-L04-04, 05, 06)
  - Given ảnh đã chỉnh, When chọn `graduation`, Then `params_hash`, ảnh và History giữ nguyên, sidecar lưu id chuẩn kể cả sau khi mở lại. When áp, Then saturation +5 trong miền schema, WB giữ nguyên với warmth 0, đúng một entry nếu có đổi, Undo một lần khôi phục ảnh. Với warmth khác 0, kiểm WB as-shot, kẹp/step và lưu mode custom; với preset/retouch opt-in, kiểm thứ tự, Undo và rollback khi lỗi. Given `street` và chọn kèm làm đẹp, Then giữ nguyên các lớp đang có.
  - Kiểm chứng: TC-INT-CTX-001, TC-INT-CTX-002, TC-GOLD-CTX-001
- **AC-L04-03** (REQ-L04-07, 08, 09)
  - Given `corporate`, When áp kèm làm đẹp, Then giữ tông da, không áp liquify, R06 nhận trần ΔL* = 4 và G-07/G-11 bật; preset gợi ý không có LUT/grain. Given `night_neon`, Then G-06 tắt; ngữ cảnh khác vẫn theo R06 kể cả khi preset có tag `intentional_cast`. Thao tác tay vượt trần chỉ có cảnh báo.
  - Kiểm chứng: TC-INT-CTX-003, TC-GOLD-CTX-001
- **AC-L04-04** (REQ-L04-10, 23)
  - Given profile lỗi, pack vắng hoặc thiếu mục khuyến nghị, When nạp, Then kẹp/lọc/dự phòng theo hợp đồng và log mã tĩnh. Given sidecar lưu id đã gỡ, Then resolve `none` và giữ id; đổi phiên bản profile/pack vẫn render ảnh đã chỉnh bit-identical.
  - Kiểm chứng: TC-UNIT-CTX-003, TC-UNIT-CTX-004, TC-GOLD-CTX-001
- **AC-L04-05** (REQ-L04-11) — **Hoãn sau v1**: round-trip profile tuỳ chỉnh và kiểm trần khi nhập.
  - Kiểm chứng: TC-INT-CTX-004 (sau v1)
- **AC-L04-06** (REQ-L04-12, 13, 15)
  - Given `graduation`, When mở thư viện, Then thứ tự = recommended → khớp → còn lại, có huy hiệu bằng chữ và giữ lọc/thứ tự L01. Áp preset có `avoid_context` khớp ⇒ toast có lý do; thử nghiệm hiện nhãn theo provenance. Cùng metadata cho cùng thứ tự, không đọc hoặc lưu đặc trưng mặt/da.
  - Kiểm chứng: TC-E2E-CTX-001, TC-INT-CTX-005
- **AC-L04-07** (REQ-L04-14) — **Hoãn sau v1**: kiểm gợi ý tất định có lý do theo đặc trưng ảnh.
  - Kiểm chứng: TC-UNIT-CTX-005 (sau v1)
- **AC-L04-08** (REQ-L04-16, 17)
  - Given pack phát hành, When kiểm tệp, Then ≥ 30 preset, mọi preset đủ provenance, id ngữ cảnh, skin_protect, Amount, vi/en, giấy phép và có bằng chứng pass/pass. Báo cáo thiếu hoặc pack chưa đạt ⇒ không phát hành.
  - Kiểm chứng: TC-UNIT-TRD-001
- **AC-L04-09** (REQ-L04-18)
  - Given TRD-SET và ứng viên, When chạy ở default và 150, Then báo cáo theo preset × nhóm Monk × Amount, đạt khi đủ mọi tiêu chí. Kiểm cả khuôn mặt có hue gốc ngoài dải (tiến gần dải đạt, đi xa trượt) và lưu golden cho preset đạt trên 10 ảnh chuẩn.
  - Kiểm chứng: TC-GOLD-TRD-001
- **AC-L04-10** (REQ-L04-19)
  - Given ứng viên qua cổng máy, When chạy BAP, Then lưu điểm ẩn danh và quyết định từng preset; chỉ phát hành nếu ≥ 30 đạt, mọi preset trượt có lý do.
  - Kiểm chứng: TC-E2E-TRD-001
- **AC-L04-11** (REQ-L04-20, 21)
  - Given locale theo hợp đồng và văn bản preset pack, When chạy lint/quét từ cấm, Then parity vi/en, tooltip ngắn ≤ 80 ký tự, preset đổi da chỉ qua recipe R03, pseudo-locale +40 % không cắt chữ.
  - Kiểm chứng: TC-UNIT-CTX-006, TC-E2E-CTX-002, TC-GOLD-TRD-001
- **AC-L04-12** (REQ-L04-22)
  - Given người dùng mới (n ≥ 10) chọn thể loại Kỷ yếu trong U07, When mở ảnh mới, chọn preset và xuất, Then mặc định `graduation` và trung vị ≤ 3 phút; bỏ qua ⇒ `none`; mở ảnh có sidecar ⇒ giữ ngữ cảnh đã lưu.
  - Kiểm chứng: TC-E2E-CTX-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Nạp + validate 15 profile | ≤ 10 ms | criterion |
| Đổi ngữ cảnh → thứ tự preset cập nhật | ≤ 100 ms p95 (2 000 preset) | e2e |
| "Áp ngữ cảnh" (không kèm retouch) → frame | trong ngân sách preset L01 (NFR-004) | e2e |
| Cổng máy 1 preset × 50 ảnh × 2 Amount | ≤ 5 phút CI (Tier B) | CI log |
| Người mới "mở → ngữ cảnh → preset → xuất" | ≤ 3 phút trung vị (NFR-055) | usability |

## 6. UX, i18n, tooltip, hướng dẫn
- Bộ chọn ở Develop dùng `context.profile.select`, tiêu đề mục tiêu, danh sách "Tránh" và mức retouch bằng chữ. Nút "Áp ngữ cảnh" có tooltip giải thích thao tác chọn giữ nguyên ảnh; cả hai ô tuỳ chọn mặc định tắt. Khi không có preset đủ điều kiện, ô kèm preset vô hiệu.
- Thư viện hiện huy hiệu bằng chữ; toast thông tin xuất hiện sau khi áp preset không hợp. Dùng bộ chọn bằng bàn phím và nhãn cho trình đọc màn hình.
- Dùng hợp đồng `contracts/i18n-keys.md` và sổ tay `09-preset-va-ngu-canh` với các anchor `#ngu-canh`, `#preset`, `#goi-preset`.

## 7. Dữ liệu & hợp đồng
- `contracts/context_profile.schema.json` — dữ liệu profile hệ thống; phần `retouch` đồng bộ SPEC-R06.
- `contracts/context_profile_types.rs` — kiểu Rust cho dữ liệu, `ContextSummary` và `ApplyContextOpts`.
- `contracts/ipc-context.md` — `ctx_list`, `ctx_get`, `ctx_set_for_images`, `ctx_apply`, lỗi F04 và quy tắc cập nhật sidecar/History.
- `contracts/profiles-catalog.md`, `contracts/trend-pack-manifest.md`, `contracts/bap-lite-protocol.md`, `contracts/i18n-keys.md`.

## 8. Rủi ro & phụ thuộc
- BLK-002, báo cáo pass/pass đủ 30 preset và khóa nhà phát hành L01 là điều kiện phát hành pack.
- R06 cung cấp `resolve`, `defaults_for` và `limit`; R01–R04 cung cấp dựng lớp. L01 hiện bỏ qua recipe khi áp, nên các ứng viên dùng recipe chỉ đủ điều kiện khi đường áp thật và cổng ảnh đã kiểm được recipe.
- Dùng renderer P11/P04 và vùng mặt/da M03/M04 cho cổng máy; không dùng kết quả của renderer bỏ bước cần đo. Đồng bộ với phiên P13 đang mở để không ghi đè chỉnh sửa đang autosave.
- Hệ số warmth là dữ liệu ước lượng cần xác nhận bằng golden; RISK-006/011/017 được theo dõi qua cổng và cập nhật dữ liệu.

## 9. Câu hỏi mở (đã chốt — CHG-0099)
- [x] Q1 — Dùng đúng 15 id theo Concept §2 và DEC-097. Studio/Ảnh viện → `prewedding`, Cổ phục → `aodai`. Hoãn ngữ cảnh ngoài trời/phong cảnh riêng để giữ phạm vi v1.
- [x] Q2 — `graduation` và `aodai` mức 1 theo BR-009, DEC-087/089, JSON hiện hành và snapshot R06.
- [x] Q3 — `prewedding` mức 2 theo BR-010, DEC-089, JSON hiện hành và snapshot R06; smoothing nguồn 45 được giới hạn khi áp theo R06.
- [x] Q4 — Giữ −6 mired/đơn vị warmth trong [−2, 2] cho profile, theo đề xuất; dùng nền as-shot P05 và kiểm golden. Chuyển WB research của preset vẫn dùng hệ số −3 theo L01.
- [x] Q5 — Lưu `meta.context_id` đã có trong P13 v3 (CHG-006, DEC-095), nên context đi cùng sidecar khi di chuyển ảnh.
- [x] Q6 — Ghi id chuẩn `mens`, đọc cả `male` theo DEC-097; R02 đã nhận hai dạng, chuẩn hóa ở biên trước khi gọi R02/R03.
- [x] Q7 — Hoãn phát hành pack nếu BLK-002 còn mở, < 30 preset pass/pass hoặc chưa có chữ ký nhà phát hành. Concept §4.4 yêu cầu BAP cho mọi preset trend phát hành.
- [x] Q8 — Loại 纯欲风 theo DEC-096. Giữ 多巴胺 là ứng viên `cn_duobaan_01` ở Amount 70, skin_protect ≥ 70 và đủ hai cổng như mọi preset; độ bão hòa cao cần kiểm trên ảnh thật.
- [x] Q9 — `vn_tet_aodai_01` là ứng viên `internal`; Curator tạo tham số, ghi nguồn cảm hứng và field tự tạo. Mục thiếu dữ liệu đo phải chờ cổng, do research không có bộ tham số để xác minh.
- [x] Q10 — Dùng kiểm khoảng cách hue Lab D50 tới [42°, 55°] không tăng trên mỗi mặt thay cho quota 90 %. Giữ trần Δh 8°, ΔL* và chênh Monk theo DEC-031/037/073, để tông gốc ngoài dải không bị ép vào một tông.
