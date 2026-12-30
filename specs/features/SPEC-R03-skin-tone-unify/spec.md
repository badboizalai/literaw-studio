---
id: SPEC-R03
title: "Màu da: đều màu (loang chroma, mặt–cổ–tay), khử đỏ/mạch máu, tông da tương đối 冷白皮 cool-white · 暖白皮 warm-white · 奶油肌 cream · 蜜糖肌 honey (mặc định giữ nguyên), trần Δh/C*/ΔL*, mục tiêu DEC-037, ΔE mặt–cổ, hook R06, công bằng Monk"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging/Color Scientist (C — màu da, Lab, mục tiêu DEC-037) · Trend Curator + UX (C — định nghĩa preset, BAP rút gọn) · QA (C — bias Monk) · Content (C — văn bản không phân biệt tông da)
refs:
  fr: [FR-084, FR-087, FR-088, FR-041, FR-128, FR-129, FR-130]
  us: [US-063, US-035, US-066]
  nfr: [NFR-004, NFR-012, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-010, BR-013, BR-014, BR-015]
  imp: [IMP-RET-002, IMP-RET-010, IMP-RET-011]
  adr: []
  dec: [DEC-004, DEC-007, DEC-010, DEC-019, DEC-031, DEC-033, DEC-037, DEC-045, DEC-058, DEC-072, DEC-073, DEC-074, DEC-076, DEC-078]
  risk: [RISK-006, RISK-007]
  blk: [BLK-002]
  depends: [SPEC-M04, SPEC-P07, SPEC-P08, SPEC-R01, SPEC-R06, SPEC-M03, SPEC-P04, SPEC-P02, SPEC-P13]
  consumers: [SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R03 — Đều màu da, khử đỏ, tông da

> Thuật ngữ: Concept Clarity §2, §4.1 trục **C. Màu da** (hue Lab 42–55°, C* 18–28, lệch skin line ≤ ±12°, mặt–cổ ΔE ≤ 4, ΔL* ≤ +8), §4.2 (level 3 "+ đều màu"), §4.3–4.4 (BAP, BAP rút gọn cho preset). Hiến chương 4.1, 4.3, 7.1, 7.2 (mô tả trung thực, không hứa "chuẩn ai"), 7.4, 9. Quyết định: **DEC-037** — (1) mục tiêu đánh giá Lab h_ab 42–55° tâm 48°, C* 18–28; (2) dải bảo vệ da h_ab 20–75° raised-cosine; **DEC-058** — một `protect_weight` duy nhất do **SPEC-P08** sở hữu (R03 dùng lại, không định nghĩa lại); DEC-031 (bias). P07 cung cấp phép đối chiếu `literaw_testkit::skin_shift::skin_shift`; N15 nhận N14 sau chuỗi màu N11–N13. DEC-073/074/076 chốt không gian màu, thứ tự lớp và rào chắn preset. Định nghĩa dùng chung (Oklab/CIELAB, `W_f`, `NG_σ`, ROI, `SkinMetrics`, thứ tự lớp, giao thức Monk): **SPEC-R01 `contracts/skin-common.md`**. Nguồn: `09_BEAUTY_STANDARDS_CONTEXT.md` §2 (khoa học màu da, đạo đức "làm trắng da" §2.5), §4.1, §8 (G-05, G-06); `08_TREND_CHINA.md` (#6 冷白皮, #7 奶油肌, §3 "thống nhất cổ-mặt, bỏ vàng/xám"); `03_CHINESE_TOOLS.md` §2; `05_RETOUCH_ENGINE.md` §2.2, §2.4; `03_COLOR_SCIENCE.md` §4.1, §5.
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
  - **Hoãn sau v1:** khớp tông giữa nhiều người/cả album, phân loại Fitzpatrick/Monk và gợi ý tông da theo phân loại (FR-130). Gợi ý theo ngữ cảnh thuộc L04; cảnh báo lệch tông thuộc R06. Hoãn khảo sát 100+ người xem, bộ chọn/mask cọ riêng cho R03 và tối ưu gộp kernel.
  - Hiển thị cảnh báo (SPEC-R06); look/preset tổng thể (SPEC-L01/L04).
  - Bất kỳ thanh trượt "làm trắng da" riêng (09_BEAUTY §2.5).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R03-01 | Ubiquitous | Mọi phép R03 SHALL chạy trong Oklab của P04 trên chuỗi N15 (đầu vào từ N14 sau N11–N13). Tính `w = protect_weight(x_working, Some(α_skin))` một lần trên pixel Rec.2020 tuyến tính đầu vào N15 bằng hàm P08 (DEC-037/058); hàm đã nhân alpha. `α_skin` lấy từ A04, gồm `face_skin` và phần thân hợp lệ theo lớp (§7). Dùng opacity/100 của phong bì để nhân hệ số hiệu chỉnh. Khi tắt lớp hoặc hiệu chỉnh bằng 0 SHALL trả đúng bit đầu vào lớp; số đo/ngưỡng màu SHALL tính trong CIELAB D50 qua MT-1 của P04. | DEC-037, DEC-058, 03_COLOR §5 |
| REQ-R03-02 | Ubiquitous | Lớp `skin_even` SHALL tính theo mặt f: `(A1, B1) = NG_{0,02·W_f}(a, b; s_f)`, `(A2, B2) = NG_{0,08·W_f}(a, b; s_f)`, tham chiếu `(a_r, b_r)` = trung vị có trọng số của (A1, B1) trên ba vùng M03 `skin_patch_left`, `skin_patch_right`, `skin_patch_forehead`; rồi `(a, b)' = (a, b) − u·w·[0,8·φ·((A1, B1) − (A2, B2)) + 0,5·((A2, B2) − (a_r, b_r))]` với u = `amount`/100; L SHALL không đổi. | FR-084, US-063, 05_RETOUCH §2.2 |
| REQ-R03-03 | Ubiquitous | Hệ thống SHALL dùng hệ số giữ ửng `φ = 1 − (keep_flush/100)·m_flush·[δ_a > 0]` với `m_flush` = vùng gò má (elip tâm giữa `cheek_*` và khóe mắt dưới, bán trục 0,12×0,09·W_f, feather 0,04·W_f) và δ_a = A1 − A2; mặc định `keep_flush` = 40. | 09_BEAUTY §2.4, FR-084 |
| REQ-R03-04 | Optional | WHERE `body_match` > 0 và có `body_skin` cùng `neck` đáng tin cậy của một mặt, hệ thống SHALL dời màu da thân/cổ về da mặt: `(a, b)' += v·w_b·((a_r, b_r) − (a_n, b_n))`, `L' = L + v·w_b·clamp(L_rf − L_n, −0,04, +0,04)`. `v` = `body_match`/100, nhân opacity; `(L_n, a_n, b_n)` là trung vị `neck` theo mặt của M04, `L_rf` là trung vị L da mặt. `w_b` dùng trọng số REQ-R03-01 cho alpha thân ngoài vùng mặt, suy giảm từ 1 trong 1,5·face_h dưới cằm về 0 ở 4·face_h. | FR-084, 09_BEAUTY §2.5 G-05 |
| REQ-R03-05 | Ubiquitous | Lớp `skin_redness` SHALL: (1) nền `(a_b, b_b) = NG_{0,05·W_f}(a, b; s_f·ν)` với `ν = 1 − smoothstep(0, 2σ̂_a, a − median(a))` (loại điểm đỏ khỏi nền, σ̂_a = MAD theo mặt); (2) chi tiết rộng `NG_{0,004·W_f}(a, b; s_f)` và chi tiết hẹp `(a_v, b_v) = NG_{0,001·W_f}(a, b; s_f)`; tại mỗi pixel, `(a_d, b_d)` là cặp có `a` lớn hơn (CHG-0088); (3) đỏ dư `e = max(0, a_d − a_b − 0,5·σ̂_a)`, cổng hue `g_h = smoothstep(1°, 4°, h_b − h_d)` (Oklab, pixel đỏ hơn nền); (4) `ω = smoothstep(0, 2σ̂_a, e)·g_h·(1 − (keep_flush/100)·m_flush)`; (5) `(a, b)' = (a, b) − ρ·0,85·w·ω·((a_d, b_d) − (a_b, b_b))` với ρ = `amount`/100, khi `a > a_b`, kẹp phần giảm để `a' ≥ a_b`; khi `a ≤ a_b`, giữ pixel; L* Lab D50 SHALL không đổi: sau khi đổi `(a, b)`, nhân RGB tuyến tính với `Y_trước/Y_sau`. Pixel có ω = 0 không qua bước này (CHG-0088). | FR-087, US-063 |
| REQ-R03-06 | Ubiquitous | Lớp `skin_tone` SHALL áp preset p với Amount A ∈ [0,1] (= `amount`/100): `L' = L·(1 + A·w·ΔL_p/70)`, `h' = h + A·w·Δh_p`, `C' = max(C·(1 + A·w·(κ_p − 1)), min(C, C_floor))` (Oklab LCh, `C_floor` = 0,030), theo bảng `contracts/tone-presets.md` (Amount 100): `keep` (0, 0°, 1,00), `cool_white` (+4, −4°, 0,88), `warm_white` (+3, +1°, 0,95), `cream` (+2, +2°, 0,88, highlight_soft 0,3), `honey` (−1, +3°, 1,08). | FR-088, US-035, 08_TREND_CHINA #6 #7 |
| REQ-R03-07 | Ubiquitous | Preset `cream` SHALL thêm làm dịu highlight da: với q90 = phân vị 90 của L da mặt, `L' ← q90 + (L' − q90)·(1 − 0,3·A·w)` khi L' > q90 và Amount hiệu lực khác 0; không preset nào được nâng L tại pixel đã ≥ trắng khuếch tán (L ≥ 1,0). | FR-088, 08_TREND_CHINA #7 |
| REQ-R03-08 | Ubiquitous | Trần preset SHALL được bảo đảm ở mọi Amount: \|Δh_ab\| mỗi pixel ≤ 4°, tỉ lệ C*ab sau/trước ∈ [0,85; 1,10] (chroma trước bằng 0 thì giữ chroma 0), ΔL* trung bình da mặt ≤ +6 và ≤ `ResolvedContext.max_delta_l` (8 mặc định, 4 doanh nghiệp), C*ab trung bình sau ≥ min(C*ab trước, 12). Giảm hiệu chỉnh và kiểm lại trong Lab D50 theo `contracts/tone-presets.md`. | 05_RETOUCH §2.4, 09_BEAUTY §4.1, BR-013 |
| REQ-R03-09 | Ubiquitous | Với `apply_to` mặc định = `all_skin` và có số đo cổ hợp lệ, mọi preset ở Amount ≤ 100 SHALL giữ mức tăng ΔE00 mặt–cổ ≤ +0,5 so với đầu vào lớp preset. Giảm Amount hiệu lực nếu cần. Với `all_skin` hoặc `face_only`, hệ thống SHALL cung cấp `face_neck_de` trước/sau chồng lớp da cho R06; vắng plane cổ hoặc không đủ mẫu thì trả null. | 09_BEAUTY §2.5, §8 G-05 |
| REQ-R03-10 | Ubiquitous | Trên mặt có hue trung bình da trước trong [42°, 55°] (DEC-037(1)), mọi preset ở Amount ≤ 100 SHALL giữ hue trung bình sau trong [42°, 55°] cho ≥ 95 % mặt, và thay đổi lệch skin line vectorscope ≤ 4°; `skin_even` và `skin_redness` SHALL không làm hue trung bình rời khỏi dải nếu trước đó ở trong. | DEC-037, Concept §4.1 C, G-06 |
| REQ-R03-11 | Ubiquitous | `skin_even` ở amount 70 SHALL giảm chênh màu trung bình giữa các vùng da (trán, má trái, má phải, mũi, cằm — và cổ khi `body_match` = 100) ≥ 30 %, đo bằng ΔE00 cặp vùng với L* chuẩn hóa về trung bình (phần chroma–hue); độ lệch chuẩn chroma dải M của da SHALL giảm ≥ 30 %. | FR-084, US-063 |
| REQ-R03-12 | Ubiquitous | `skin_redness` ở amount 100 SHALL giảm a*-dư trung bình trên vùng đỏ (e > 0) ≥ 50 % và ≤ 90 % (không xóa hết), ΔL* **tối đa** trên vùng đó ≤ 0,5 (L* Lab D50, CHG-0088), hue trung bình da đổi ≤ 2°; pixel không đỏ (ω = 0) bit-identical. Mạch mảnh SHALL đo ở `W_f ≥ 512`. | FR-087 |
| REQ-R03-13 | Event | WHEN gọi `ret_apply_auto`, hệ thống SHALL áp mức wire `light`/1, `natural`/2, `studio`/3 theo §6.1 và hợp đồng IPC R03. Mức 1 không tạo lớp R03; mức 2 tạo `skin_redness` 20 + `skin_even` 30; mức 3 tạo 40 + 50. Mức 2–3 chỉ tạo `skin_tone` khi người dùng gửi tông khác `keep` (Amount 40). `newborn` SHALL bỏ qua áp tự động R03; `corporate` SHALL chặn riêng tông tự động. | Concept §4.2, BR-008, BR-010, FR-128 |
| REQ-R03-14 | Unwanted | IF ảnh mới mở hoặc `ret_apply_auto` không có `skinTone`, THEN hệ thống SHALL giữ các lớp tông đã lưu và không tạo hoặc tự đổi tông. Mặc định là `keep`; chỉ áp tông khi người dùng chọn rõ ràng. | 09_BEAUTY §2.5, Constitution 7.1 |
| REQ-R03-15 | Event | WHEN tham số retouch đổi, hệ thống SHALL cập nhật `SkinMetrics.{mean_dlab, face_neck_de, tone_preset, tone_amount}` theo giao thức R01 §5 trên số đo Lab D50 trước/sau chồng lớp da. R06 đọc số đo cho G-05 và tông hiệu lực cho G-06 theo `guardrail-rules.md`; R03 SHALL chỉ cung cấp số đo, R06 quyết định cảnh báo. | FR-129, FR-130, BR-013, IMP-RET-010 |
| REQ-R03-16 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (`skin-common.md` §7): với mỗi preset ở Amount 40 và 100, chênh \|Δh_ab\| trung bình giữa nhóm ≤ 1° và chênh tỉ lệ ΔL*/L*_trước ≤ 5 điểm %; không nhóm nào có C*ab sau < 12 khi trước ≥ 12 (không "xám tro"); `skin_even`/`skin_redness`: chênh mức giảm chỉ số (REQ-R03-11/12) ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu). | DEC-031, Constitution 7.4 |
| REQ-R03-17 | Ubiquitous | Mỗi preset tông da khác `keep` SHALL qua **BAP rút gọn** (Concept §4.4: ≥ 10 người xem, ≥ 10 ảnh trải Monk 3–8 trở lên) trước khi phát hành, đạt "da đẹp" ≥ gốc − 0,3 và không nhóm Monk nào thấp hơn trung bình > 0,5; preset không đạt SHALL bị ẩn khỏi bản phát hành. | Concept §4.3–4.4, Constitution 7.2 |
| REQ-R03-18 | Ubiquitous | Tham chiếu/thống kê màu (a_r, b_r, σ̂_a, q90, trung vị cổ) SHALL tính một lần trên ROI mặt giảm mẫu (`skin-common.md` §4), dùng chung preview/export; preview vs export ΔE00 p95 ≤ 1,0, tile vs full max ≤ 0,1; CPU f32 tham chiếu, GPU khớp ΔE00 p99 ≤ 0,05. | DEC-045, Constitution 4.2, NFR-039 |
| REQ-R03-19 | State | WHILE người dùng kéo slider R03, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C), phần R03 ≤ 5 ms Tier B; render 24MP đủ ≤ 0,5 s Tier B GPU / ≤ 1,2 s CPU. | NFR-004, DEC-023 |
| REQ-R03-20 | State | WHILE mask da của mặt `low_confidence`, mặt nhỏ hơn ngưỡng R01, hoặc `capability` < Basic, `ret_apply_auto` SHALL bỏ qua mặt đó theo hợp đồng R01. WHILE thiếu plane thân đáng tin cậy hoặc có nhiều mặt và không có quyền sở hữu mask thân theo mặt, `all_skin` SHALL render như `face_only` + info; `body_match` có hiệu lực 0. Basic chỉ dùng khi đạt gate M04. | REQ-M04-08, REQ-M04-09 |
| REQ-R03-21 | Ubiquitous | Lớp `skin_even`, `skin_redness`, `skin_tone` SHALL lưu theo `contracts/skin_tone.schema.json` tại `/retouch/layers` trong params/2 và ở gốc sidecar/3, theo thứ tự `skin-common.md` §6. Lưu id preset và Amount nguyên 0–100; bảng preset là hằng v1, số đo và Amount hiệu lực chỉ ở bộ nhớ. | REQ-P13-03, Constitution 2.1 |
| REQ-R03-22 | Ubiquitous | Mọi control R03 SHALL có key i18n 4 trường (DEC-007), tooltip ≤ 80 ký tự (DEC-010), bàn phím/aria-label; văn bản SHALL mô tả preset là **lựa chọn thẩm mỹ** (không phải chuẩn đẹp), không dùng từ ngữ xếp hạng tông da, có tên gốc CN/EN trong tooltip dài. | Constitution 5–7, 11, 09_BEAUTY §2.3, §2.5 |
| REQ-R03-23 | Ubiquitous | Thống kê màu da của người được chụp SHALL chỉ ở bộ nhớ/cache cục bộ, không log, không gửi mạng. | Constitution 1.3–1.4, NFR-046 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R03-01** (REQ-R03-01, REQ-R03-21)
  - Given lớp R03 bất kỳ với hiệu chỉnh 0 (kể cả preset `keep`), `enabled = false`, opacity 0 hoặc mask 0, When render CPU và GPU, Then bit-identical với đầu vào lớp; Given pixel nền cam (tường gỗ) ngoài mask da và pixel môi trong vùng da giãn, Then không đổi (w = 0 nhờ alpha A04 đã được truyền vào `protect_weight`).
  - Kiểm chứng: TC-UNIT-SKIN-070, TC-UNIT-SKIN-071, TC-GOLD-SKIN-070
- **AC-R03-02** (REQ-R03-02, REQ-R03-03, REQ-R03-11)
  - Given G3 (30 chân dung) và SYN-TONE (da tổng hợp có loang đỏ/vàng biết trước, vùng trán–má lệch màu), When `skin_even` amount 70 (`keep_flush` 40), Then ΔE00 chroma–hue giữa vùng giảm ≥ 30 %, độ lệch chuẩn chroma dải M giảm ≥ 30 %, |ΔL| mọi pixel ≤ 1e-6 (L không đổi), ửng hồng gò má còn ≥ 50 % biên độ δ_a ban đầu.
  - Kiểm chứng: TC-GOLD-SKIN-070, TC-UNIT-SKIN-072
- **AC-R03-03** (REQ-R03-04, REQ-R03-09)
  - Given ảnh có mặt sáng hơn cổ (ΔE00 mặt–cổ = 7), When `body_match` 0/50/100, Then ΔE00 mặt–cổ giảm đơn điệu, ở 100 giảm ≥ 40 %; |ΔL| cổ ≤ 0,04; da tay xa > 4·face_h không đổi; Given preset `cool_white` 100 `apply_to = all_skin`, Then ΔE00 mặt–cổ tăng ≤ +0,5.
  - Kiểm chứng: TC-GOLD-SKIN-071
- **AC-R03-04** (REQ-R03-05, REQ-R03-12)
  - Given SYN-TONE có mảng đỏ (rosacea giả) và mạch mảnh (rộng 0,003·W_f) + G3 mặt đỏ, When `skin_redness` 0/50/100, Then a*-dư vùng đỏ giảm 50–90 % ở 100, mạch mảnh giảm ≥ 50 %, ΔL* ≤ 0,5, hue trung bình đổi ≤ 2°, pixel ω = 0 hoặc a ≤ a_b bit-identical, và hiệu chỉnh không đưa a xuống dưới a_b.
  - Kiểm chứng: TC-UNIT-SKIN-073, TC-GOLD-SKIN-072
- **AC-R03-05** (REQ-R03-06, REQ-R03-07)
  - Given patch da tổng hợp L 0,45…0,85, h_ok 40…80°, C 0,03…0,12 và mỗi preset ở A = 0/0,4/1, When áp (w = 1), Then ứng viên Oklab trước khi áp trần Lab khớp công thức ± 1e-5; `cream` nén vùng trên q90 đúng hệ số; pixel L ≥ 1,0 không tăng; A = 0 bit-identical.
  - Kiểm chứng: TC-UNIT-SKIN-074, TC-GOLD-SKIN-073
- **AC-R03-06** (REQ-R03-08)
  - Given G3 và Context Profile mặc định / `corporate`, When mỗi preset Amount 100, Then mọi pixel |Δh_ab| ≤ 4°, tỉ lệ C*ab ∈ [0,85; 1,10], ΔL* trung bình ≤ +6 (mặc định) và ≤ +4 (corporate, A hiệu lực bị hạ), C*ab trung bình sau ≥ min(trước, 12).
  - Kiểm chứng: TC-GOLD-SKIN-073, TC-UNIT-SKIN-075
- **AC-R03-07** (REQ-R03-10)
  - Given mặt trong G3 có hue trung bình trước ∈ [42°, 55°], When mỗi preset Amount 100 và `skin_even`/`skin_redness` 100, Then ≥ 95 % mặt giữ hue sau ∈ [42°, 55°], đổi lệch skin line ≤ 4°.
  - Kiểm chứng: TC-GOLD-SKIN-074
- **AC-R03-08** (REQ-R03-13, REQ-R03-14)
  - Given ảnh mới mở, When gọi `ret_apply_auto{level:'studio'}` không `skinTone`, Then có `skin_redness` 40 + `skin_even` 50 và chưa có preset tông; với `skinTone:'warm'`, có `skin_tone{preset:warm_white, amount:40}` nếu đã qua gate. `light` và `newborn` không tạo lớp R03; `corporate` + `skinTone:'cool'` chặn riêng tông, báo `ctx_blocked`. `keep` gỡ lớp tông auto được chọn; lớp thủ công giữ nguyên.
  - Kiểm chứng: TC-INT-SKIN-070
- **AC-R03-09** (REQ-R03-15)
  - Given R06 mock, When đổi preset/amount, Then `SkinMetrics` đúng phiên bản có `mean_dlab` (ΔL*, Δh_ab, ΔC*ab), `face_neck_de` trước/sau hoặc null, `tone_preset` và `tone_amount` hiệu lực. Kiểm Lab D50 bằng fixture có delta đã biết và đối chiếu với P07 trong testkit. R06 quyết định cảnh báo.
  - Kiểm chứng: TC-INT-SKIN-071
- **AC-R03-10** (REQ-R03-16)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm hoặc "không đủ dữ liệu"), When đo mỗi preset ở 40 và 100, `skin_even` 70, `skin_redness` 100, Then chênh |Δh| ≤ 1°, chênh ΔL*/L* ≤ 5 điểm %, không nhóm nào C*ab sau < 12 khi trước ≥ 12, chênh mức giảm ≤ 5 điểm %; báo cáo CI95. Thiếu n hợp lệ thì gate chưa đạt.
  - Kiểm chứng: TC-GOLD-SKIN-075
- **AC-R03-11** (REQ-R03-17)
  - Given BAP rút gọn mỗi preset (≥ 10 người xem, ≥ 10 ảnh trải nhiều nhóm Monk, gốc / preset 40 / preset 100), When chấm mù, Then preset 40 "da đẹp" ≥ gốc − 0,3, không nhóm Monk thấp hơn trung bình > 0,5; preset trượt bị đánh dấu ẩn trong build.
  - Kiểm chứng: TC-E2E-SKIN-070
- **AC-R03-12** (REQ-R03-18, REQ-R03-19)
  - Given 61MP 6 mặt, When export tile vs full và kéo slider R03 100 lần trên Tier A/B/C, Then tile vs full ΔE00 max ≤ 0,1, preview vs export p95 ≤ 1,0, GPU vs CPU p99 ≤ 0,05, frame p95 ≤ 16/33/60 ms, phần R03 ≤ 5 ms Tier B và render 24MP ≤ 0,5 s Tier B GPU / ≤ 1,2 s CPU.
  - Kiểm chứng: TC-INT-SKIN-072, TC-PERF-SKIN-070
- **AC-R03-13** (REQ-R03-20)
  - Given mặt `low_confidence` hoặc mặt < 64 px, When gọi tự động, Then bỏ qua với lý do R01. Given mặt đủ điều kiện nhưng chỉ có Basic hoặc thiếu mask thân hợp lệ, Then `all_skin` render như `face_only` + info, `body_match` hiệu lực 0, `face_neck_de` null khi thiếu cổ. Với nhiều mặt, không áp lớp của từng mặt lên cùng mask thân toàn cục.
  - Kiểm chứng: TC-INT-SKIN-073
- **AC-R03-14** (REQ-R03-22)
  - Given locale vi/en, When rà nội dung + lint, Then key control có 4 trường, ≤ 80 ký tự, tooltip dài có tên gốc (冷白皮 / cool-fair…), không có từ "chuẩn", "đẹp hơn", "da xấu"; Content ký duyệt; điều khiển được bằng bàn phím.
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
| 0–1 | — | — | — |
| 2 (`natural`) | 20 | 30 (40) | Chọn rõ bằng `skinTone`, Amount 40 |
| 3 (`studio`) | 40 | 50 (40) | Chọn rõ bằng `skinTone`, Amount 40 |

- Theo R01, mức 0 dùng `ret_layer_delete` cho các lớp tự động được chọn. Lệnh lấy level tường minh; dùng `ResolvedContext` của R06 cho mặc định/trần. `newborn` bỏ qua R03 tự động, `elderly`/`mens` kẹp `skin_even` tự động ở 30, `corporate` chặn `skin_tone` tự động và dùng `max_delta_l = 4` cả khi chỉnh tay. R03 hoãn gợi ý tông theo ngữ cảnh.
- Slider: `amount` 0–100 cho mỗi lớp (bước 1), `keep_flush` 0–100, `body_match` 0–100 (mặc định 0), `apply_to` {`all_skin`, `face_only`}, preset {keep, cool_white, warm_white, cream, honey}. Amount preset tối đa 100 (không 0–200 như L01).
### 6.2 i18n & tooltip
- **Key có sẵn:** `retouch.skin.even_tone`, `retouch.skin.cool_white`, `retouch.skin.warm_white`.
- **Key control mới** dưới `retouch.skin`: `even_amount`, `even_keep_flush`, `even_body_match`, `redness`, `redness_amount`, `redness_keep_flush`, `tone_preset`, `tone_keep`, `tone_cream`, `tone_honey`, `tone_amount`, `tone_apply_to`. Dùng đủ bốn trường DEC-007; chuỗi lựa chọn `apply_to` nằm trong `common.retouch`.
- **Chuỗi thường** dưới `common.retouch`: `tone_all_skin`, `tone_face_only`, `info_body_mask_unavailable`, `info_ctx_blocked`. UI dùng cơ chế R01 cho bỏ qua mặt nhỏ hoặc mask tin cậy thấp. Lỗi dùng `common.error.*` theo hợp đồng IPC.
- Tooltip mẫu `retouch.skin.tone_honey.tooltip_short` = "Da ấm khỏe kiểu mật ong, không làm sáng da." (≤ 80). Tooltip dài mỗi preset nêu hướng biến đổi (sáng/lạnh/ấm/chroma), "lựa chọn thẩm mỹ, không phải chuẩn", tên gốc CN/EN.
- T-R03-10 cập nhật hai key `cool_white`/`warm_white` ở vi/en thành “Da sáng lạnh”/“Da sáng ấm” và “Bright cool skin”/“Bright warm skin”. Tên gốc CN/EN nằm trong tooltip dài; dùng “Da kem” và “Da mật ong” cho hai tông còn lại (DEC-076).
- **Sổ hướng dẫn:** `06-retouch-da#deu-mau-da`, `#khu-do`, `#tong-da` (bảng preset, ví dụ đa tông da, đoạn đạo đức "sáng da là lựa chọn").
### 6.3 Rào chắn thẩm mỹ & A11y
- Mặc định không đổi tông (`keep`); trần cứng REQ-R03-08; áp chung mặt + cổ/thân để tránh "mặt trắng cổ đen"; biến đổi **tương đối** (cùng hướng, tỉ lệ cho mọi tông da), có preset không làm sáng (`honey`).
- A11y: chọn preset bằng radio group bàn phím; mô tả bằng văn bản, không chỉ ô màu.

## 7. Dữ liệu & hợp đồng
- `contracts/tone-presets.md` — bảng preset, trần, cách hạ Amount hiệu lực theo Context Profile, quy trình thêm/sửa preset (BAP rút gọn).
- `contracts/skin_tone_types.rs` — `SkinEvenParams`, `SkinRednessParams`, `SkinToneParams`, `TonePreset`, `ApplyTo`, `ToneCaps` và `SkinColorStats`.
- `contracts/skin_tone.schema.json` — lớp `skin_even`, `skin_redness`, `skin_tone`.
- `contracts/ipc-retouch-tone.md` — phần mở rộng của `ret_apply_auto`, `ret_layer_upsert` và `ret_get_metrics` theo SPEC-R01/F04; L01 giữ id preset trong `retouch_recipe`.
- Đường dẫn P02 `/retouch/layers/{i}/params/{amount,keep_flush,body_match,preset,apply_to}` theo từng type ở schema R03. N15 `RetouchLayers` nhận N14 + A04; lớp dùng `face_ref` cùng cấp `ai` theo P13 và id mặt hiện tại của M03 qua A02. Không dirty phân tích AI khi đổi lớp.
- A04 lấy `face_skin` theo mặt; vùng mắt/môi bị loại bằng mask M04. Với một mặt, `all_skin` lấy max alpha mặt/thân hợp lệ, loại vùng bảo vệ của M04. `body_match` dùng `body_skin` ngoài mặt với `neck` của chính mặt làm tham chiếu. Với nhiều mặt, R03 v1 dùng `face_skin` theo `face_owner`; mask thân toàn cục không có quyền sở hữu theo mặt. Cổ hợp lệ vẫn dùng để đo trước/sau.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** P02 (N15/A04), P08 (`protect_weight`), P07 (đối chiếu `skin_shift` trong testkit), M04 (`face_skin`, `body_skin`, `neck`, `face_owner`), M03 (vùng `skin_patch_left`, `skin_patch_right`, `skin_patch_forehead`, điểm `cheek_*`), R01 (NG, `SkinMetrics`, IPC), R06 (`ResolvedContext`), P04 (Oklab, Lab D50, ΔE00), P13 (sidecar).
- **Rủi ro:** (1) ánh sáng màu (đèn vàng/neon) → tham chiếu da lệch; R03 tương đối nên giữ cast có chủ đích, G-06 do R06; (2) trang điểm đậm (phấn trắng, má hồng) → `keep_flush` + `protect_weight`; (3) Reduced có `neck` theo mặt (M04 Q10), nhưng thiếu plane hoặc độ tin cậy thấp sẽ bỏ ghép và trả null khi không đo được; (4) preset ưa chuộng thị trường (giảm vàng mạnh) có thể bị trần cắt → BAP rút gọn quyết; (5) nhạy cảm văn hóa/đạo đức "làm trắng" (RISK-006) → mặc định `keep`, văn bản trung tính, preset `honey`.

## 9. Câu hỏi mở (đã chốt ở Gate S1/S2)
- [x] Q1 — Giữ `C*ab sau/trước ∈ [0,85; 1,10]`, hue ≤ 4°/pixel và sàn chống xám. DEC-076 chốt các trần; đánh giá trong Lab D50, dù biến đổi dùng Oklab.
- [x] Q2 — Dùng LCh tương đối trên mask da theo DEC-073/076. Tham số HSL toàn cục thuộc P07; giữ màu nền và tôn trọng tông gốc.
- [x] Q3 — Giữ id và key cũ, đổi nhãn thành “Da sáng lạnh/Da sáng ấm”, bỏ tham chiếu Douyin trong văn bản UI và giữ tên gốc CN/EN trong tooltip dài theo DEC-076.
- [x] Q4 — Đo giảm chênh vùng bằng ΔE00 ở cùng L* trong Lab D50. Chỉ sửa chroma ở bước đều màu mặt để giữ khối; đo riêng ΔE00 mặt–cổ đầy đủ cho `body_match`.
- [x] Q5 — Giữ `honey` trong v1 khi đạt Monk và BAP theo Concept Q-11 và DEC-076. `keep` vẫn là mặc định.
- [x] Q6 — Giữ wire `cool|warm|keep`, thêm `cream|honey`, ánh xạ vào id lưu của L01/R03. Chốt hợp đồng tại R03; sinh bindings và tăng minor ở task thực hiện để wire cũ vẫn đọc được.
- [x] Q7 — Hoãn phân loại Fitzpatrick/Monk và gợi ý theo tông. R03 chỉ biến đổi theo chọn lựa rõ ràng; L04 sở hữu gợi ý ngữ cảnh, R06 sở hữu cảnh báo. Quyền riêng tư và đa dạng theo Hiến chương 1/7.
- [x] Q8 — Dùng bảng và hệ số 0,8/0,5/0,85 của draft làm tham chiếu v1; đo trên G3/SYN-TONE, qua golden, Monk và BAP rút gọn trước phát hành. Hoãn khảo sát 100+; hiệu chỉnh số đã khóa cần CHG và review golden.
- [x] Q9 — Chênh lệch giữa nhóm Monk giữ ≤ 1° cho góc và ≤ 5 điểm % cho tỉ lệ (mục tiêu ≤ 3 điểm %), theo DEC-072/031. Thiếu mẫu hợp lệ thì gate chưa đạt.
