---
id: SPEC-R03
title: "Màu da: đều màu (loang chroma, mặt–cổ–tay), khử đỏ/mạch máu, tông da tương đối 冷白皮 cool-white · 暖白皮 warm-white · 奶油肌 cream · 蜜糖肌 honey (mặc định giữ nguyên), trần Δh/C*/ΔL*, mục tiêu DEC-037, ΔE mặt–cổ, hook R06, công bằng Monk"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging/Color Scientist (C — màu da, Lab, mục tiêu DEC-037) · Trend Curator + UX (C — định nghĩa preset, BAP rút gọn) · QA (C — bias Monk) · Content (C — văn bản không phân biệt tông da)
refs:
  fr: [FR-084, FR-087, FR-088, FR-041, FR-128, FR-129, FR-130]
  us: [US-063, US-035, US-066]
  nfr: [NFR-004, NFR-012, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-010, BR-013, BR-014, BR-015]
  imp: [IMP-RET-002, IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-019, DEC-031, DEC-033, DEC-037, DEC-045, DEC-058]
  risk: [RISK-006, RISK-007]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-P07, SPEC-P08, SPEC-R01, SPEC-M03, SPEC-P04, SPEC-P02, SPEC-P13]
  consumers: [SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R03 — Đều màu da, khử đỏ, tông da

> Thuật ngữ: Concept Clarity §2, §4.1 trục **C. Màu da** (hue Lab 42–55°, C* 18–28, lệch skin line ≤ ±12°, mặt–cổ ΔE ≤ 4, ΔL* ≤ +8), §4.2 (level 3 "+ đều màu"), §4.3–4.4 (BAP, BAP rút gọn cho preset). Hiến chương 4.1, 4.3, 7.1, 7.2 (mô tả trung thực, không hứa "chuẩn ai"), 7.4, 9. Quyết định: **DEC-037** — (1) mục tiêu đánh giá Lab h_ab 42–55° tâm 48°, C* 18–28; (2) dải bảo vệ da h_ab 20–75° raised-cosine; **DEC-058** — một `protect_weight` duy nhất do **SPEC-P08** sở hữu (R03 dùng lại, không định nghĩa lại); DEC-031 (bias). Phụ thuộc **SPEC-P07**: API đo `skin_shift(before, after, skin_mask)` (plan P07 §2.12) và thứ tự N11–N13 trước N15. Định nghĩa dùng chung (Oklab/CIELAB, `W_f`, `NG_σ`, ROI, `SkinMetrics`, thứ tự lớp, giao thức Monk): **SPEC-R01 `contracts/skin-common.md`**. Nguồn: `09_BEAUTY_STANDARDS_CONTEXT.md` §2 (khoa học màu da, đạo đức "làm trắng da" §2.5), §4.1, §8 (G-05, G-06); `08_TREND_CHINA.md` (#6 冷白皮, #7 奶油肌, §3 "thống nhất cổ-mặt, bỏ vàng/xám"); `03_CHINESE_TOOLS.md` §2; `05_RETOUCH_ENGINE.md` §2.2, §2.4; `03_COLOR_SCIENCE.md` §4.1, §5.
>
> **Clean-room:** định nghĩa preset là **biến đổi tương đối** trong LCh do dự án tự đặt từ mô tả xu hướng công khai (zhihu/smzdm — chỉ mô tả hướng màu) và nghiên cứu màu da ưa thích (Zeng & Luo; Cao, Luo & Liu CIC 2020). Không dùng preset/LUT/.xmp của bên thứ ba ("光影神话", 美图云修, PixCake…); tính năng 多人肤色统一/妆容保护 của sản phẩm khác chỉ là tham chiếu hành vi.

## 1. Bối cảnh & mục tiêu
Sau dặm mụn (R02) và trước/sau mịn da (R01), retoucher cần **màu da sạch, đều**: bớt loang đỏ–vàng, má đỏ ửng không đều, mạch máu lộ, mặt khác màu cổ (thường do trang điểm/ánh sáng — "mặt trắng cổ đen"). Thị trường Trung/Hàn/Việt còn chuộng các **tông da** có tên — 冷白皮 (sáng lạnh), 暖白皮 (sáng ấm), 奶油肌 (kem mềm) — và cần một lựa chọn **không làm sáng** như 蜜糖肌 (mật ong, khỏe ấm) để tôn trọng đa dạng (Constitution 7.4, 09_BEAUTY §2.5). R03 làm việc **trên vùng da có mask** (không HSL toàn cục như P07), với **biến đổi tương đối** so với màu da gốc của chính người đó, có trần cứng (Δh, C*, ΔL*) và số đo cho guardrail G-05 (mặt–cổ, ΔL*) và G-06 (lệch skin line).

Người hưởng lợi: retoucher ảnh viện (đều màu 1 click, tông da theo yêu cầu khách), photographer cưới/kỷ yếu (mặt–cổ đồng màu), người được chụp (giữ bản sắc tông da, không bị "tẩy trắng" mặc định).

## 2. Phạm vi
- **Trong phạm vi:**
  - Lớp `skin_even` — đều màu chroma: loang vừa (theo `W_f`) + chênh vùng (trán/má/mũi/cằm), giữ ửng hồng tự nhiên (`keep_flush`), tùy chọn khớp da cổ/thân về mặt (`body_match`).
  - Lớp `skin_redness` — khử đỏ lan tỏa và mạch máu nhỏ trên da (không gồm môi, lòng trắng mắt).
  - Lớp `skin_tone` — preset tông da `keep` (mặc định), `cool_white`, `warm_white`, `cream`, `honey` với Amount 0–100; biến đổi tương đối LCh; làm dịu highlight cho `cream`; áp trên da mặt + cổ/thân (`apply_to`).
  - Trần, mục tiêu DEC-037(1), skin line, ΔE mặt–cổ; `SkinMetrics.tone_*`, `mean_dlab`, `face_neck_de` cho R06.
  - Mặc định theo level 0–3 và Context Profile; `ret_apply_auto{skinTone}`.
  - Kiểm thử: golden, property, công bằng Monk, BAP rút gọn mỗi preset (Concept §4.4).
- **Ngoài phạm vi (Out of scope):**
  - HSL toàn cục, bảng "Tông da" trên HSL (FR-041 — SPEC-P07/U03), `skin_protect` cho LUT (SPEC-P08), WB/cân bằng trắng (SPEC-P05).
  - Mask da/cổ/bộ phận (SPEC-M04), làm mịn độ sáng (SPEC-R01), quầng thâm, đốm, nếp nhăn (SPEC-R02), môi/mắt/răng/mạch máu mắt (SPEC-R04).
  - Đồng bộ tông da **nhiều người/cả album** (多人肤色统一 — SPEC-U08, dùng lại `skin_tone` với tham chiếu nhóm).
  - Hiển thị cảnh báo (SPEC-R06); look/preset tổng thể (SPEC-L01/L04).
  - Bất kỳ thanh trượt "làm trắng da" riêng (09_BEAUTY §2.5).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R03-01 | Ubiquitous | Mọi phép R03 SHALL chạy trong Oklab trên đầu vào N15 (sau N11–N13, gồm `skin_protect` của P08), trọng số `w = α_skin · protect_weight(x, α_skin)` với `protect_weight` của SPEC-P08 (DEC-037/058, tính trên đầu vào N15) và `α_skin` = mask `face_skin` (hoặc ∪ `body_skin` theo `apply_to`); pixel `w·|Δ| = 0` SHALL giữ nguyên bit; số đo/ngưỡng SHALL tính trong CIELAB D50. | DEC-037, DEC-058, 03_COLOR §5 |
| REQ-R03-02 | Ubiquitous | Lớp `skin_even` SHALL tính theo mặt f: `(A1, B1) = NG_{0,02·W_f}(a, b; s_f)`, `(A2, B2) = NG_{0,08·W_f}(a, b; s_f)`, tham chiếu `(a_r, b_r)` = trung vị có trọng số của (A1, B1) trên `skin_sample_patches` (má trái, má phải, trán — M03); rồi `(a, b)' = (a, b) − u·w·[0,8·φ·((A1, B1) − (A2, B2)) + 0,5·((A2, B2) − (a_r, b_r))]` với u = `amount`/100; L SHALL không đổi. | FR-084, US-063, 05_RETOUCH §2.2 |
| REQ-R03-03 | Ubiquitous | Hệ thống SHALL dùng hệ số giữ ửng `φ = 1 − (keep_flush/100)·m_flush·[δ_a > 0]` với `m_flush` = vùng gò má (elip tâm giữa `cheek_*` và khóe mắt dưới, bán trục 0,12×0,09·W_f, feather 0,04·W_f) và δ_a = A1 − A2; mặc định `keep_flush` = 40. | 09_BEAUTY §2.4, FR-084 |
| REQ-R03-04 | Optional | WHERE `body_match` > 0 và có mask `body_skin`/`neck`, hệ thống SHALL dời màu da thân/cổ về da mặt: `(a, b)' += v·w_b·((a_r, b_r) − (a_n, b_n))`, `L' = L + v·w_b·clamp(L_rf − L_n, −0,04, +0,04)` với v = `body_match`/100, `(L_n, a_n, b_n)` = trung vị da cổ/thân, `L_rf` = trung vị L da mặt, `w_b` = mask `body_skin` × suy giảm theo khoảng cách tới mặt (1 trong 1,5·face_h dưới cằm, về 0 ở 4·face_h). | FR-084, 09_BEAUTY §2.5 G-05 |
| REQ-R03-05 | Ubiquitous | Lớp `skin_redness` SHALL: (1) nền `(a_b, b_b) = NG_{0,05·W_f}(a, b; s_f·ν)` với `ν = 1 − smoothstep(0, 2σ̂_a, a − median(a))` (loại điểm đỏ khỏi nền, σ̂_a = MAD theo mặt); (2) chi tiết `(a_d, b_d) = NG_{0,004·W_f}(a, b; s_f)`; (3) đỏ dư `e = max(0, a_d − a_b − 0,5·σ̂_a)`, cổng hue `g_h = smoothstep(1°, 4°, h_b − h_d)` (Oklab, pixel đỏ hơn nền); (4) `ω = smoothstep(0, 2σ̂_a, e)·g_h·(1 − (keep_flush/100)·m_flush)`; (5) `(a, b)' = (a, b) − ρ·0,85·w·ω·((a_d, b_d) − (a_b, b_b))` với ρ = `amount`/100, không giảm a dưới nền (`a' ≥ a_b`); L SHALL không đổi. | FR-087, US-063 |
| REQ-R03-06 | Ubiquitous | Lớp `skin_tone` SHALL áp preset p với Amount A ∈ [0,1] (= `amount`/100): `L' = L·(1 + A·w·ΔL_p/70)`, `h' = h + A·w·Δh_p`, `C' = max(C·(1 + A·w·(κ_p − 1)), min(C, C_floor))` (Oklab LCh, `C_floor` = 0,030), theo bảng `contracts/tone-presets.md` (Amount 100): `keep` (0, 0°, 1,00), `cool_white` (+4, −4°, 0,88), `warm_white` (+3, +1°, 0,95), `cream` (+2, +2°, 0,88, highlight_soft 0,3), `honey` (−1, +3°, 1,08). | FR-088, US-035, 08_TREND_CHINA #6 #7 |
| REQ-R03-07 | Ubiquitous | Preset `cream` SHALL thêm làm dịu highlight da: với q90 = phân vị 90 của L da mặt, `L' ← q90 + (L' − q90)·(1 − 0,3·A·w)` khi L' > q90; không preset nào được nâng L tại pixel đã ≥ trắng khuếch tán (L ≥ 1,0). | FR-088, 08_TREND_CHINA #7 |
| REQ-R03-08 | Ubiquitous | Trần SHALL được bảo đảm ở mọi Amount: \|Δh_ab\| mỗi pixel ≤ 4°, tỉ lệ C*ab sau/trước ∈ [0,85; 1,10], ΔL* trung bình da mặt ≤ +6 và ≤ `ctx.max_delta_L` (Context Profile: 8 mặc định, 4 doanh nghiệp — kẹp bằng cách hạ A hiệu lực), C*ab trung bình sau ≥ min(C*ab trước, 12). | 05_RETOUCH §2.4, 09_BEAUTY §4.1, BR-013 |
| REQ-R03-09 | Ubiquitous | Với `apply_to` mặc định = `all_skin` (face_skin ∪ body_skin), mọi preset ở Amount ≤ 100 SHALL không làm tăng ΔE00 mặt–cổ quá +0,5 so với trước preset; với `apply_to` = `face_only`, hệ thống SHALL báo `face_neck_de` để R06 xét G-05. | 09_BEAUTY §2.5, §8 G-05 |
| REQ-R03-10 | Ubiquitous | Trên mặt có hue trung bình da trước trong [42°, 55°] (DEC-037(1)), mọi preset ở Amount ≤ 100 SHALL giữ hue trung bình sau trong [42°, 55°] cho ≥ 95 % mặt, và thay đổi lệch skin line vectorscope ≤ 4°; `skin_even` và `skin_redness` SHALL không làm hue trung bình rời khỏi dải nếu trước đó ở trong. | DEC-037, Concept §4.1 C, G-06 |
| REQ-R03-11 | Ubiquitous | `skin_even` ở amount 70 SHALL giảm chênh màu trung bình giữa các vùng da (trán, má trái, má phải, mũi, cằm — và cổ khi `body_match` = 100) ≥ 30 %, đo bằng ΔE00 cặp vùng với L* chuẩn hóa về trung bình (phần chroma–hue); độ lệch chuẩn chroma dải M của da SHALL giảm ≥ 30 %. | FR-084, US-063 |
| REQ-R03-12 | Ubiquitous | `skin_redness` ở amount 100 SHALL giảm a*-dư trung bình trên vùng đỏ (e > 0) ≥ 50 % và ≤ 90 % (không xóa hết), ΔL* vùng đó ≤ 0,5, hue trung bình da đổi ≤ 2°; pixel không đỏ (ω = 0) bit-identical. | FR-087 |
| REQ-R03-13 | Event | WHEN `ret_apply_auto{level, skinTone}` được gọi, hệ thống SHALL tạo lớp R03 theo §6.1 (level 0–1 không lớp R03; level 2 `skin_redness` 20 + `skin_even` 30; level 3 `skin_redness` 40 + `skin_even` 50) và `skin_tone` **chỉ khi** `skinTone` ≠ `keep` (Amount 40); Context Profile `newborn` SHALL không có `skin_redness`/`skin_even`, `corporate` SHALL chặn `skin_tone` tự động (chỉ thủ công). | Concept §4.2, BR-008, BR-010, FR-128 |
| REQ-R03-14 | Unwanted | IF người dùng chọn preset nhưng `ret_apply_auto` không có `skinTone`, hoặc ảnh mới mở, THEN hệ thống SHALL không tự áp bất kỳ preset làm sáng nào (`skin_tone` mặc định `keep`); preset chỉ áp khi người dùng hoặc Context Profile chọn rõ ràng. | 09_BEAUTY §2.5, Constitution 7.1 |
| REQ-R03-15 | Event | WHEN lớp R03 đổi, hệ thống SHALL cập nhật `SkinMetrics.{mean_dlab, face_neck_de, tone_preset, tone_amount}` dùng `skin_shift` của SPEC-P07 cho Δh/ΔC trên mask da, và trả cho R06 (G-05 ΔL* > +8 hoặc mặt–cổ ΔE > 4; G-06 lệch skin line > 12°); R03 SHALL không tự hiển thị cảnh báo. | FR-129, FR-130, BR-013, IMP-RET-010 |
| REQ-R03-16 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (`skin-common.md` §7): với mỗi preset ở Amount 40 và 100, chênh |Δh_ab| trung bình giữa nhóm ≤ 1° và chênh tỉ lệ ΔL*/L*_trước ≤ 5 điểm %; không nhóm nào có C*ab sau < 12 khi trước ≥ 12 (không "xám tro"); `skin_even`/`skin_redness`: chênh mức giảm chỉ số (REQ-R03-11/12) ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu). | DEC-031, Constitution 7.4 |
| REQ-R03-17 | Ubiquitous | Mỗi preset tông da SHALL qua **BAP rút gọn** (Concept §4.4: ≥ 10 người xem, ≥ 10 ảnh trải Monk 3–8 trở lên) trước khi phát hành, đạt "da đẹp" ≥ gốc − 0,3 và không nhóm Monk nào thấp hơn trung bình > 0,5; preset không đạt SHALL bị ẩn khỏi bản phát hành. | Concept §4.3–4.4, Constitution 7.2 |
| REQ-R03-18 | Ubiquitous | Tham chiếu/thống kê màu (a_r, b_r, σ̂_a, q90, trung vị cổ) SHALL tính một lần trên ROI mặt giảm mẫu (`skin-common.md` §4) dùng chung preview/export; preview vs export ΔE00 p95 ≤ 1,0, tile vs full max ≤ 0,1; CPU f32 tham chiếu, GPU khớp ΔE00 p99 ≤ 0,05. | DEC-045, Constitution 4.2, NFR-039 |
| REQ-R03-19 | State | WHILE người dùng kéo slider R03, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C), phần R03 ≤ 5 ms Tier B; render 24MP đủ ≤ 0,5 s Tier B GPU / ≤ 1,2 s CPU. | NFR-004, DEC-023 |
| REQ-R03-20 | State | WHILE mask da của mặt `low_confidence`, hoặc `capability` < Basic, `ret_apply_auto` SHALL không tạo lớp R03 cho mặt đó; WHILE không có `body_skin` (cấp Basic), `apply_to = all_skin` SHALL suy biến về `face_only` và báo `info`. | REQ-M04-08, REQ-M04-09 |
| REQ-R03-21 | Ubiquitous | Lớp `skin_even`, `skin_redness`, `skin_tone` SHALL lưu theo `contracts/skin_tone.schema.json` trong `retouch.layers[]`, thứ tự `skin-common.md` §6; preset lưu bằng id (`cool_white`…) + Amount, không lưu giá trị số của bảng (đổi bảng theo `impl_version` + ghi chú migration). | REQ-P13-03, Constitution 2.1 |
| REQ-R03-22 | Ubiquitous | Mọi control R03 SHALL có key i18n 4 trường (DEC-007), tooltip ≤ 80 ký tự (DEC-010), bàn phím/aria-label; văn bản SHALL mô tả preset là **lựa chọn thẩm mỹ** (không phải chuẩn đẹp), không dùng từ ngữ xếp hạng tông da, có tên gốc CN/EN trong tooltip dài. | Constitution 5–7, 11, 09_BEAUTY §2.3, §2.5 |
| REQ-R03-23 | Ubiquitous | Thống kê màu da của người được chụp SHALL chỉ ở bộ nhớ/cache cục bộ, không log, không gửi mạng. | Constitution 1.3–1.4, NFR-046 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R03-01** (REQ-R03-01, REQ-R03-21)
  - Given lớp R03 bất kỳ với amount 0, `enabled = false`, hoặc mask 0, When render CPU và GPU, Then bit-identical với đầu vào N15; Given pixel nền cam (tường gỗ) ngoài mask da và pixel môi trong vùng da giãn, Then không đổi (w = 0 nhờ mask × `protect_weight`).
  - Kiểm chứng: TC-UNIT-SKIN-070, TC-UNIT-SKIN-071
- **AC-R03-02** (REQ-R03-02, REQ-R03-03, REQ-R03-11)
  - Given G3 (30 chân dung) và SYN-TONE (da tổng hợp có loang đỏ/vàng biết trước, vùng trán–má lệch màu), When `skin_even` amount 70 (`keep_flush` 40), Then ΔE00 chroma–hue giữa vùng giảm ≥ 30 %, độ lệch chuẩn chroma dải M giảm ≥ 30 %, |ΔL| mọi pixel ≤ 1e-6 (L không đổi), ửng hồng gò má còn ≥ 50 % biên độ δ_a ban đầu.
  - Kiểm chứng: TC-GOLD-SKIN-070, TC-UNIT-SKIN-072
- **AC-R03-03** (REQ-R03-04, REQ-R03-09)
  - Given ảnh có mặt sáng hơn cổ (ΔE00 mặt–cổ = 7), When `body_match` 0/50/100, Then ΔE00 mặt–cổ giảm đơn điệu, ở 100 giảm ≥ 40 %; |ΔL| cổ ≤ 0,04; da tay xa > 4·face_h không đổi; Given preset `cool_white` 100 `apply_to = all_skin`, Then ΔE00 mặt–cổ tăng ≤ +0,5.
  - Kiểm chứng: TC-GOLD-SKIN-071
- **AC-R03-04** (REQ-R03-05, REQ-R03-12)
  - Given SYN-TONE có mảng đỏ (rosacea giả) và mạch mảnh (rộng 0,003·W_f) + G3 mặt đỏ, When `skin_redness` 0/50/100, Then a*-dư vùng đỏ giảm 50–90 % ở 100, mạch mảnh giảm ≥ 50 %, ΔL* ≤ 0,5, hue trung bình đổi ≤ 2°, pixel ω = 0 bit-identical, không pixel nào a' < a_b.
  - Kiểm chứng: TC-UNIT-SKIN-073, TC-GOLD-SKIN-072
- **AC-R03-05** (REQ-R03-06, REQ-R03-07)
  - Given patch da tổng hợp L 0,45…0,85, h_ok 40…80°, C 0,03…0,12 và mỗi preset ở A = 0/0,4/1, When áp (w = 1), Then L, h, C theo công thức ± 1e-5; `cream` nén vùng trên q90 đúng hệ số; pixel L ≥ 1,0 không tăng; A = 0 bit-identical.
  - Kiểm chứng: TC-UNIT-SKIN-074
- **AC-R03-06** (REQ-R03-08)
  - Given G3 và Context Profile mặc định / `corporate`, When mỗi preset Amount 100, Then mọi pixel |Δh_ab| ≤ 4°, tỉ lệ C*ab ∈ [0,85; 1,10], ΔL* trung bình ≤ +6 (mặc định) và ≤ +4 (corporate, A hiệu lực bị hạ), C*ab trung bình sau ≥ min(trước, 12).
  - Kiểm chứng: TC-GOLD-SKIN-073, TC-UNIT-SKIN-075
- **AC-R03-07** (REQ-R03-10)
  - Given mặt trong G3 có hue trung bình trước ∈ [42°, 55°], When mỗi preset Amount 100 và `skin_even`/`skin_redness` 100, Then ≥ 95 % mặt giữ hue sau ∈ [42°, 55°], đổi lệch skin line ≤ 4°.
  - Kiểm chứng: TC-GOLD-SKIN-074
- **AC-R03-08** (REQ-R03-13, REQ-R03-14)
  - Given ảnh mới mở và `ret_apply_auto{level:3}` không `skinTone`, Then có `skin_redness` 40 + `skin_even` 50, **không** có `skin_tone`; Given `skinTone:'warm'`, Then `skin_tone{preset:warm_white, amount:40}`; Given Context `newborn`, Then không lớp R03; Given `corporate` + `skinTone:'cool'`, Then không tự áp, trả lý do `ctx_blocked`.
  - Kiểm chứng: TC-INT-SKIN-070
- **AC-R03-09** (REQ-R03-15)
  - Given R06 mock, When đổi preset/amount, Then `SkinMetrics` có `mean_dlab` (ΔL*, Δh, ΔC từ `skin_shift` của P07), `face_neck_de` trước/sau, `tone_preset`, `tone_amount`; R03 không phát cảnh báo UI.
  - Kiểm chứng: TC-INT-SKIN-071
- **AC-R03-10** (REQ-R03-16)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm hoặc "không đủ dữ liệu"), When đo mỗi preset ở 40 và 100, `skin_even` 70, `skin_redness` 100, Then chênh |Δh| ≤ 1°, chênh ΔL*/L* ≤ 5 điểm %, không nhóm nào C*ab sau < 12 khi trước ≥ 12, chênh mức giảm ≤ 5 điểm %; báo cáo CI95.
  - Kiểm chứng: TC-GOLD-SKIN-075
- **AC-R03-11** (REQ-R03-17)
  - Given BAP rút gọn mỗi preset (≥ 10 người xem, ≥ 10 ảnh trải nhiều nhóm Monk, gốc / preset 40 / preset 100), When chấm mù, Then preset 40 "da đẹp" ≥ gốc − 0,3, không nhóm Monk thấp hơn trung bình > 0,5; preset trượt bị đánh dấu ẩn trong build.
  - Kiểm chứng: TC-E2E-SKIN-070
- **AC-R03-12** (REQ-R03-18, REQ-R03-19)
  - Given 61MP 6 mặt, When export tile vs full và kéo slider R03 100 lần trên Tier A/B/C, Then tile vs full ΔE00 max ≤ 0,1, preview vs export p95 ≤ 1,0, GPU vs CPU p99 ≤ 0,05, frame p95 ≤ 16/33/60 ms, render 24MP ≤ 0,5 s Tier B.
  - Kiểm chứng: TC-INT-SKIN-072, TC-PERF-SKIN-070
- **AC-R03-13** (REQ-R03-20)
  - Given mặt `low_confidence` và ảnh chỉ có cấp Basic, When `ret_apply_auto{level:3, skinTone:'cream'}`, Then mặt low_confidence không có lớp; cấp Basic → `apply_to` suy biến `face_only` + `info`.
  - Kiểm chứng: TC-INT-SKIN-073
- **AC-R03-14** (REQ-R03-22)
  - Given locale vi/en, When rà nội dung + lint, Then key 4 trường, ≤ 80 ký tự, tooltip dài có tên gốc (冷白皮 / cool-fair…), không có từ "chuẩn", "đẹp hơn", "da xấu"; Content ký duyệt; điều khiển được bằng bàn phím.
  - Kiểm chứng: TC-E2E-SKIN-071
- **AC-R03-15** (REQ-R03-23)
  - Given proxy đếm mạng và log `trace`, When áp R03 cho 20 ảnh, Then 0 byte mạng, log không chứa a_r/b_r/trung vị màu/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-SKIN-074

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau đo. 24MP, 1 mặt, p95, mask đã cache.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Kéo slider R03 → frame | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-SKIN-070 |
| Phần R03 trong frame (3 lớp) | ≤ 2 ms | ≤ 5 ms | ≤ 12 ms | ≤ 40 ms | TC-PERF-SKIN-070 |
| Thống kê tham chiếu (ROI ≤ 1024) | ≤ 10 ms | ≤ 25 ms | ≤ 60 ms | ≤ 120 ms | TC-PERF-SKIN-070 |
| Render 24MP đủ | ≤ 0,2 s | ≤ 0,5 s | ≤ 1,2 s | ≤ 1,2 s | TC-PERF-SKIN-070 |
- **VRAM:** ≤ 32 MB thêm (plane a,b dải thô f16 theo ROI). **Chất lượng:** golden ΔE00 mean ≤ 0,20 · p95 ≤ 0,6 · SSIM ≥ 0,99; GPU vs CPU p99 ≤ 0,05; ngưỡng màu §3 (REQ-R03-08..12); bias Monk §3 REQ-R03-16.

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Mặc định theo level & Context Profile
| Level | `skin_redness` | `skin_even` (keep_flush) | `skin_tone` |
|---|---|---|---|
| 0–1 | — | — | `keep` |
| 2 | 20 | 30 (40) | `keep` trừ khi `skinTone` |
| 3 | 40 | 50 (40) | `keep` trừ khi `skinTone` (Amount 40) |
| Ngữ cảnh | `newborn`: không R03 · `elderly`/`mens` (alias `male` → `mens`, DEC-097): `skin_even` ≤ 30 · `corporate`: `skin_tone` không tự áp, `ctx.max_delta_L` = 4 · Studio/Ảnh viện (BR-010): gợi ý (không tự áp) `cool_white`/`warm_white` | | |
- Slider: `amount` 0–100 cho mỗi lớp (bước 1), `keep_flush` 0–100, `body_match` 0–100 (mặc định 0), `apply_to` {`all_skin`, `face_only`}, preset {keep, cool_white, warm_white, cream, honey}. Amount preset tối đa 100 (không 0–200 như L01).
### 6.2 i18n & tooltip
- **Key có sẵn:** `retouch.skin.even_tone`, `retouch.skin.cool_white`, `retouch.skin.warm_white`.
- **Key mới:** `retouch.skin.tone_preset`, `retouch.skin.tone_keep`, `retouch.skin.tone_cream`, `retouch.skin.tone_honey`, `retouch.skin.tone_amount`, `retouch.skin.tone_apply_to`, `retouch.skin.even_keep_flush`, `retouch.skin.even_body_match`, `retouch.skin.redness`, `retouch.skin.redness_amount`; thông báo `retouch.skin.info_body_mask_unavailable`, `retouch.skin.info_ctx_blocked`.
- Tooltip mẫu `retouch.skin.tone_honey.tooltip_short` = "Da ấm khỏe kiểu mật ong, không làm sáng da." (≤ 80). Tooltip dài mỗi preset nêu hướng biến đổi (sáng/lạnh/ấm/chroma), "lựa chọn thẩm mỹ, không phải chuẩn", tên gốc CN/EN.
- Nhãn hiện có "Da trắng lạnh/ấm" và tooltip "kiểu Douyin" mâu thuẫn tinh thần 09_BEAUTY §2.5 → Q3.
- **Sổ hướng dẫn:** `06-retouch-da#deu-mau-da`, `#khu-do`, `#tong-da` (bảng preset, ví dụ đa tông da, đoạn đạo đức "sáng da là lựa chọn").
### 6.3 Rào chắn thẩm mỹ & A11y
- Mặc định không đổi tông (`keep`); trần cứng REQ-R03-08; áp chung mặt + cổ/thân để tránh "mặt trắng cổ đen"; biến đổi **tương đối** (cùng hướng, tỉ lệ cho mọi tông da), có preset không làm sáng (`honey`).
- A11y: chọn preset bằng radio group bàn phím; mô tả bằng văn bản, không chỉ ô màu.

## 7. Dữ liệu & hợp đồng
- `contracts/tone-presets.md` — bảng preset, trần, cách hạ Amount hiệu lực theo Context Profile, quy trình thêm/sửa preset (BAP rút gọn).
- `contracts/skin_tone_types.rs` — `SkinEvenParams`, `SkinRednessParams`, `SkinToneParams`, `TonePreset`, `ApplyTo`, `ToneCaps`, trait `SkinColorRef`.
- `contracts/skin_tone.schema.json` — lớp `skin_even`, `skin_redness`, `skin_tone`.
- IPC: `ret_apply_auto{skinTone}` mở rộng giá trị `'cool'|'warm'|'cream'|'honey'|'keep'` (05_API_CONTRACTS hiện có `'cool'|'warm'|'keep'`), `ret_layer_upsert`, `ret_get_metrics` — SPEC-R01 `contracts/ipc-retouch-skin.md`.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** SPEC-P08 (`protect_weight`, DEC-058), SPEC-P07 (`skin_shift`, thứ tự N11–N13), SPEC-M04 (`face_skin`, `body_skin`, `neck` — M04 Q10), SPEC-M03 (`skin_sample_patches`, `cheek_*`), SPEC-R01 (`skin-common.md`, `SkinMetrics`), P04 (Oklab, Lab D50, ΔE00), P13 (sidecar).
- **Rủi ro:** (1) ánh sáng màu (đèn vàng/neon) → tham chiếu da lệch; R03 tương đối nên giữ cast có chủ đích, G-06 do R06; (2) trang điểm đậm (phấn trắng, má hồng) → `keep_flush` + `protect_weight`; (3) `neck` chưa chốt ở M04 (Q10) → `body_match` dùng `body_skin` ∩ dải dưới hàm; (4) preset ưa chuộng thị trường (giảm vàng mạnh) có thể bị trần cắt → BAP rút gọn quyết; (5) nhạy cảm văn hóa/đạo đức "làm trắng" (RISK-006) → mặc định `keep`, văn bản trung tính, preset `honey`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Trần chroma mâu thuẫn:** 05_RETOUCH §2.4 "hue shift ≤ 4°, C ±5 %"; 08_TREND_CHINA #6 冷白皮 "orange sat −25, yellow sat −20" (≈ −15…−25 % C). Spec chọn C ∈ [0,85; 1,10]. Cần Imaging + Trend Curator chốt (DEC đề xuất R-8). — Imaging + Trend Curator — S5
- [ ] Q2 — FR-088 ghi "mỗi tông định nghĩa bằng đường cong HSL + a*b*"; spec định nghĩa bằng biến đổi LCh tương đối trên mask da (không HSL toàn cục, tránh đổi màu nền). BA xác nhận/CHG FR-088. — BA + Imaging — S5
- [ ] Q3 — Đạo đức & nhãn: 09_BEAUTY §2.5 "mặc định không có thanh trượt làm trắng da"; locale hiện có "Da trắng lạnh/ấm", tooltip "kiểu Douyin". Đề xuất đổi nhãn thành "Da sáng lạnh / Da sáng ấm" (giữ tên gốc trong tooltip dài) — Content + PO + Trend Curator. — Content + PO — S5
- [ ] Q4 — FR-084 "chênh lệch màu giữa các vùng da giảm ≥ 30 % (ΔE)": spec đo phần chroma–hue (L* chuẩn hóa), vì làm phẳng L giữa vùng sẽ xóa khối mặt (thuộc R01 C). BA xác nhận. — BA + Imaging — S5
- [ ] Q5 — 蜜糖肌 (honey) có trong FR-088 nhưng không trong yêu cầu R03 của spec map; spec đưa vào để có lựa chọn không làm sáng. PO xác nhận phạm vi 1.0. — PO — S5
- [ ] Q6 — API `ret_apply_auto.skinTone` hiện `'cool'|'warm'|'keep'`; spec mở rộng `'cream'|'honey'` → cập nhật 05_API_CONTRACTS (thay đổi tương thích, tăng minor). — Tech Lead — S5
- [ ] Q7 — FR-130 (Profile tông da, Fitzpatrick/da châu Á) — R03 không suy luận tông da; gợi ý theo ngữ cảnh do L04. Xác nhận ranh giới. — PO + L04 owner — S6
- [ ] Q8 — Tham số bảng preset và hệ số 0,8/0,5/0,85 là `[ƯỚC LƯỢNG]`; hiệu chỉnh qua BAP rút gọn + khảo sát 100+ người xem VN (09_BEAUTY §9 #3). — Trend Curator + Imaging — S6
- [ ] Q9 — Ngưỡng bias "|Δh| ≤ 1°" giữa nhóm là đề xuất mới (DEC-031 nói điểm %); xác nhận đơn vị cho chỉ số góc (DEC đề xuất R-2). — QA + PM — S5
