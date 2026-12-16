# 09 — Chuẩn thẩm mỹ theo ngữ cảnh (Beauty Standards & Context Framework)

- **Mục đích:** Trả lời câu hỏi "đẹp là gì, đẹp trong ngữ cảnh nào" bằng khung có thể mã hoá vào app (preset, mặc định retouch, cảnh báo).
- **Phạm vi:** Màu da, tỉ lệ khuôn mặt/liquify, trend KR/JP/toàn cầu 2025–2026, ma trận ngữ cảnh, guardrails.
- **Chủ sở hữu:** Imaging/Color Scientist + Trend Curator.
- **Trạng thái:** Draft (ngày nghiên cứu 2026-12-16).
- **Liên kết:** `docs/PROJECT_BRIEF.md`, `context_profiles.json` (cùng thư mục).

> **Quy ước độ tin cậy:** `[NGUỒN]` = rút từ nguồn có link ở mục Nguồn. `[ƯỚC LƯỢNG]` = con số do nhóm đề xuất, cần hiệu chỉnh bằng beta test với 30–50 photographer VN (xem mục 8). `[CHUYÊN GIA]` = phán đoán nghề, chưa có nghiên cứu. Nhiều nguồn dưới đây tôi chỉ đọc được phần tóm tắt/đoạn trích (không đọc toàn văn) — cần kiểm tra toàn văn trước khi trích dẫn chính thức.

---

## 1. Khung tư duy: "Đẹp" = f(Chủ thể, Ngữ cảnh, Mục đích, Kênh hiển thị, Văn hoá)

Không có một "đẹp" duy nhất. App mã hoá thẩm mỹ thành **5 trục**, mỗi ngữ cảnh chọn một điểm trên mỗi trục:

| Trục | Thang | Ý nghĩa |
|---|---|---|
| T1. Độ "thật" (Authenticity) | 0 = tài liệu/nguyên bản … 3 = lý tưởng hoá cao | Ảnh phải trung thực với người thật tới đâu (CCCD, doanh nghiệp: cao; quảng cáo mỹ phẩm: thấp) |
| T2. Độ sáng/trong (Luminosity) | -2 … +2 | "透明感 / 투명 / da căng sáng" — da sáng, ít bóng đổ nặng, bóng mờ |
| T3. Độ ấm màu da (Warmth) | -2 (hồng-lạnh) … +2 (ấm-vàng) | Hồng nhạt kiểu KR/JP vs ấm khoẻ kiểu nắng VN/Đông Nam Á |
| T4. Độ "tả thực" vật liệu (Texture) | 0 = mịn tuyệt đối … 3 = giữ nguyên lỗ chân lông | Giữ kết cấu da để tránh "da nhựa" |
| T5. Độ "nostalgia/film" | 0 … 3 | Grain, halation, màu lệch (cyan/amber) kiểu エモい / flash CCD |

**Nguyên tắc nền (có bằng chứng):**
1. **Retouch vừa phải thắng retouch quá tay.** Nghiên cứu Nhật: mặt retouch nhẹ được đánh giá hấp dẫn hơn ảnh gốc, nhưng retouch quá mức bị đánh giá không hấp dẫn và không tự nhiên; preprint fMRI mô tả đường cong chữ U ngược / uncanny valley; một tóm tắt từ McGill nói mức chỉnh trung bình cho điểm hấp dẫn cao nhất, mức cao nhất bằng mức thấp nhất. `[NGUỒN: 1, 2, 3]` → app dùng **"vùng an toàn" theo ngữ cảnh** thay vì thanh trượt 0–100 mù.
2. **Retouch làm giảm độ tin cậy cảm nhận** trong bối cảnh hẹn hò (UConn "Too Hot to Trust") — nghiên cứu hẹp, chỉ tham khảo `[NGUỒN: 4]` → hồ sơ doanh nghiệp/LinkedIn nên ở mức retouch thấp `[CHUYÊN GIA]`.
3. **Xu hướng hồ sơ KR/JP 2025:** tự nhiên, ít "photoshop", chấp nhận bất đối xứng, tông muted/ánh sáng tự nhiên (từ trang giới thiệu studio, tính quảng cáo nên chỉ là tín hiệu thị trường) `[NGUỒN: 12, 13]`.

---

## 2. Khoa học màu da

### 2.1 Màu da ưa thích ≠ màu da thật
- Nghiên cứu Leeds (Zeng & Luo): màu da **ưa thích sắc độ (chroma) cao hơn màu da thật**; tâm ưa thích gộp các nhóm khoảng a*b* ≈ (21, 24), hue ≈ 49° dưới D50 `[NGUỒN: 5]`.
- Cao, Luo & Liu (CIC 2020), 3 nhóm quan sát (Caucasian, Trung Quốc, Nam Á): vùng ưa thích tập trung nhỏ quanh **C*ab ≈ 24.7, hab ≈ 46.1°**; chroma ưa thích tăng nhẹ khi CCT môi trường giảm `[NGUỒN: 7]`.
- Chen et al. (JIST 2013) với nữ Đông Á trên màn hình: ưa thích quanh a*≈25.4, b*≈50.5 ở L*=65 (đoạn trích tóm tắt; **cần kiểm tra toàn văn** vì b* này cao hơn các nghiên cứu khác) `[NGUỒN: 6]`.
- Nhóm Oriental ưa thích da ít chroma hơn Caucasian/Africa một chút (theo luận án Zeng, đoạn trích bị lỗi định dạng — cần xác minh) `[NGUỒN: 5]`. Nghiên cứu Frontiers: người tham gia Trung Quốc đại lục thích tăng "đỏ" yếu hơn và thích tăng độ sáng mạnh hơn nhóm Caucasian `[NGUỒN: 8]`.
- **Kết luận cho app:** thẩm mỹ da Đông Á nghiêng về **sáng hơn (L*↑), ít đỏ gắt (a*↓ so với ưa thích chung), hue ~ 42–55°** `[ƯỚC LƯỢNG dựa trên 5,7,8]`.

### 2.2 Đường da (skin line) trên vectorscope
- Đường "I" của vectorscope NTSC nằm ~**123°**; da đã cân trắng đúng, mọi sắc tộc, tập trung dọc đường này, chỉ khác khoảng cách tới tâm (độ bão hoà) `[NGUỒN: 9]`. Adobe Lightroom cũng có chỉ báo skin tone trong Vectorscope `[NGUỒN: 10]`.
- App: vẽ vùng "skin zone" trên vectorscope; cảnh báo khi cụm điểm da lệch > **±12° `[ƯỚC LƯỢNG]`** khỏi đường da (thường do cast xanh/lá/magenta). Ngoại lệ có chủ đích: preset エモい/neon/night.

### 2.3 Thang tông da
- **Monk Skin Tone Scale** (10 mức, CC BY 4.0) do Google + Ellis Monk, thay thế Fitzpatrick trong thị giác máy vì Fitzpatrick "poorly predictive" và thiếu đại diện da tối `[NGUỒN: 11]`. Google cảnh báo không đồng nhất shade với chủng tộc.
- App: dùng Monk 1–10 **chỉ để điều chỉnh tham số mặc định** (smoothing, độ sáng da) và **kiểm thử công bằng của AI** (face parsing/skin mask phải được test trên cả 10 mức); Fitzpatrick I–VI chỉ giữ để tương thích thuật ngữ y/thẩm mỹ. Giá trị Monk của người VN thường rơi vào khoảng giữa-sáng đến giữa `[ƯỚC LƯỢNG – cần dữ liệu thật]`.

### 2.4 Ưa thích theo quốc gia (tóm tắt, mức tin cậy thấp–trung bình)
| Thị trường | Xu hướng | Nguồn/độ tin cậy |
|---|---|---|
| Hàn | "투명" da trong, mờ mịn, hồng nhẹ; hồ sơ studio tự nhiên, muted, chấp nhận bất đối xứng | Quảng cáo studio + Harper's Bazaar KR, tín hiệu `[NGUỒN: 12, 13]` |
| Nhật | 透明感 = da mịn, ánh sáng mềm quanh mặt, màu tổng thể không nặng, bão hoà thấp, tránh ám xanh lá khi chụp bằng hắt sáng; xu hướng retouch tự nhiên | Canon Japan + WWD Japan (paywall) `[NGUỒN: 14, 15]` |
| Trung | Ưa thích độ sáng da cao hơn, ít đỏ hơn | `[NGUỒN: 8]` (một nghiên cứu) |
| Việt Nam | **Chưa tìm thấy nghiên cứu định lượng.** Giả thuyết: gần Trung/Hàn ở "da sáng, mịn" nhưng chấp nhận/ưa nền ấm vàng khoẻ hơn do nắng, và ảnh viện/cưới VN chịu ảnh hưởng mạnh Hàn–Trung | `[CHUYÊN GIA]` → khảo sát beta |

### 2.5 Đạo đức "làm trắng da"
- Mặc định **không** có thanh trượt "làm trắng da" riêng; chỉ có "Độ sáng da" và "Cân bằng màu da" với giới hạn ΔL* (xem mục 4) `[CHUYÊN GIA]`.
- Giữ nguyên "bản sắc tông da": cảnh báo khi da sáng lên quá **ΔL* > +8 `[ƯỚC LƯỢNG]`** so với gốc đã cân trắng, hoặc khi da khác tông rõ so với cổ/tay (dấu hiệu "mặt trắng cổ đen").
- Văn bản hướng dẫn nên nêu rõ: sáng da là lựa chọn thẩm mỹ/ánh sáng, không phải chuẩn giá trị; tôn trọng yêu cầu của người được chụp.

---

## 3. Thẩm mỹ khuôn mặt & giới hạn liquify

### 3.1 Tỉ lệ cổ điển
- **三庭五眼** (tam đình ngũ nhãn): mặt chia 3 phần dọc (trán–mũi–cằm) và rộng bằng 5 chiều dài mắt. Đây là chuẩn thẩm mỹ truyền thống Đông Á; **không tìm được nguồn khoa học trong đợt này** → `[CHUYÊN GIA]`. App dùng làm **lưới tham chiếu hiển thị tuỳ chọn** (từ landmark MediaPipe), KHÔNG tự động ép khuôn mặt về chuẩn.
- V-line, cằm thon: xu hướng thẩm mỹ KR/CN, `[CHUYÊN GIA]`.

### 3.2 Giới hạn liquify (tất cả `[ƯỚC LƯỢNG]` trừ khi ghi khác)
Đơn vị: % thay đổi so với kích thước gốc của bộ phận (đo bằng landmark).

| Thao tác | Tự nhiên (xanh) | Ranh giới (vàng, cảnh báo nhẹ) | Uncanny (đỏ, cảnh báo mạnh) |
|---|---|---|---|
| Phóng mắt | ≤ 5% | 5–10% | > 10% (mặc định app cảnh báo ở **15%** theo yêu cầu sản phẩm; đề xuất hạ ngưỡng đỏ xuống 12%) |
| Thu cằm/hàm (V-line) | ≤ 4% | 4–8% | > 8% |
| Thu mũi (độ rộng) | ≤ 5% | 5–10% | > 10% |
| Dáng thân (eo/đùi) | ≤ 3% | 3–6% | > 6% (kèm cảnh báo luật, mục 5) |
| Môi/độ dày | ≤ 5% | 5–10% | > 10% |
| Đối xứng tự động | ≤ 30% mức hiệu chỉnh | 30–60% | > 60% (xoá dấu hiệu cá nhân) |

- Lý do dùng vùng chứ không con số duy nhất: hiệu ứng uncanny xuất hiện khi retouch quá mức nhưng ngưỡng cụ thể phụ thuộc người xem, ngữ cảnh `[NGUỒN: 1, 2, 3]` — con số trên là điểm xuất phát cho test beta.
- Ràng buộc kỹ thuật: liquify phải **giữ pixel vùng nền thẳng** (cảnh báo khi đường thẳng/khung cửa bị cong gần vùng liquify).

---

## 4. Ma trận ngữ cảnh

Ký hiệu retouch da: **0** = không động (chỉ cân màu); **1** = nhẹ (dịu mụn tạm thời, giữ kết cấu); **2** = vừa (da đều màu, giữ lỗ chân lông mờ); **3** = cao (kiểu ảnh viện/beauty ad, vẫn có kết cấu vi mô). "Smooth" = cường độ Frequency-Separation/smoothing mặc định (% của slider tối đa). Mọi giá trị tông/số là `[ƯỚC LƯỢNG]`/`[CHUYÊN GIA]` trừ khi có dẫn nguồn — đã tổng hợp từ các trend ở mục 6–7 và kinh nghiệm nghề.

| # | Ngữ cảnh (id) | Mục tiêu | Tông / tương phản / bão hoà | Retouch da | Smooth | Liquify tối đa | Grain/film | Tránh |
|---|---|---|---|---|---|---|---|---|
| 1 | Cưới (wedding) | Hạnh phúc, ấm, thanh lịch, lâu bền (album) | Sáng, tương phản thấp–vừa, bão hoà -5…0, da hồng-ấm nhẹ | 2 | 35% | thân 3%, mặt 4% | 0–1 | Da nhựa, váy trắng cháy, ám màu lên váy |
| 2 | Pre-wedding / ảnh viện | Điện ảnh, mộng, "ảnh viện" KR/CN | Sáng-mờ (airy) hoặc cinematic; tương phản vừa; bão hoà thấp-vừa | 3 | 45% | mặt 5%, thân 4% | 0–2 | Mắt phóng, da trắng hơn cổ, bóng trắng sạch mất chiều sâu |
| 3 | Kỷ yếu / tốt nghiệp | Trẻ trung, rạng rỡ, giống bạn thật | Sáng, bão hoà vừa +5, tương phản vừa | 1–2 | 25% | mặt 3%, thân 2% | 0–1 | Retouch hàng loạt đồng phục → mặt giống nhau; làm mất nét cá nhân |
| 4 | Chân dung doanh nghiệp / CCCD | Tin cậy, chân thực, nghiêm túc | Trung tính, tương phản vừa, bão hoà 0, da đúng skin line | 0–1 | 10% | 0% (khuyến nghị tắt) | 0 | Làm đẹp rõ, đổi hình dáng; ảnh CCCD có thể bị từ chối nếu chỉnh quá |
| 5 | Quảng cáo mỹ phẩm/beauty ad | Da hoàn hảo nhưng có kết cấu, sản phẩm là chính | Sạch, tương phản vừa-cao, bão hoà vừa, màu môi/mắt chuẩn thương hiệu | 3 | 50% | mặt 4% (đo bằng landmark) | 0 | Da nhựa; **ảnh hưởng luật gắn nhãn** (mục 5); sai màu sản phẩm |
| 6 | Thời trang editorial | Ý tưởng, nghệ thuật, nhấn mạnh phong cách | Tương phản cao/thấp theo concept, bão hoà tự do | 2 | 30% | thân 5%, mặt 5% | 0–3 | Retouch làm mất chất liệu vải; liquify đường cong nền |
| 7 | Đường phố (street) | Khoảnh khắc thật, không khí | Tương phản vừa-cao, màu film, hạt vừa | 0 | 0% | 0% | 1–3 | Retouch da; xoá người nền gây mất ngữ cảnh |
| 8 | Du lịch / phong cảnh | Gợi cảm xúc nơi chốn, trời/nước đẹp | Bão hoà vừa +10, dải động rộng, vùng trời được kiểm soát | 0–1 | 10% | 0% | 0–1 | Trời giả HDR halo, xanh lá/cam bão hoà quá mức |
| 9 | Món ăn (food) | Thèm ăn, tươi, ấm | Ấm, bão hoà +10…+15, tương phản vừa, highlights kiểm soát | 0 | 0% | 0% | 0 | Cast xanh làm thức ăn "chết"; da/nước sốt bóng cháy |
| 10 | Sản phẩm (product) | Màu đúng, cạnh sắc, sạch | Trung tính, bão hoà đúng màu thật, tương phản thấp-vừa | 0 | 0% | 0% | 0 | Sai màu so với thật (khiếu nại), nền bẩn |
| 11 | Sơ sinh (newborn) | Dịu dàng, an toàn, ấm | Sáng, ấm, bão hoà thấp, tương phản thấp | 1 | 20% | 0% | 0–1 | Làm da đều quá mức (da sơ sinh có đỏ/đốm tự nhiên), cast xanh/vàng bệnh |
| 12 | Chân dung người lớn tuổi | Phẩm giá, câu chuyện, kết cấu | Tương phản vừa, trung tính-ấm, giữ chi tiết nếp nhăn | 1 | 15% | 0–2% | 0–2 | Xoá nếp nhăn → mất khuôn mặt; làm da trẻ hoá giả |
| 13 | Chân dung nam | Khoẻ khoắn, tự tin, tự nhiên | Tương phản vừa-cao, bão hoà thấp, da ít mịn | 1 | 15% | hàm 3% | 0–2 | Da quá mịn/hồng (mất nam tính), dáng V quá đà |
| 14 | Áo dài / trang phục truyền thống | Đúng màu vải, nét tôn dáng thanh lịch, bối cảnh văn hoá | Bão hoà vừa, bảo toàn màu lụa/thêu, tương phản vừa | 2 | 30% | thân 3% (đường nền thẳng) | 0–1 | Làm biến dạng hoa văn/đường may, màu vải sai |
| 15 | Đêm / neon | Không khí, cyberpunk/đèn đường | Tương phản cao, bão hoà cao có kiểm soát, cast màu cố ý | 1 | 20% | 0–2% | 1–3 | Nhiễu màu, da ám tím không kiểm soát, cảnh báo skin line tắt |

Dữ liệu máy đọc: `context_profiles.json`.

### 4.1 Mục tiêu số cho da (mặc định app)
Áp dụng sau cân trắng chuẩn; đo vùng da từ mặt nạ face parsing (BiSeNet).

| Tham số | Mục tiêu mặc định | Ghi chú |
|---|---|---|
| Hue Lab (hab) | **42–55°** (tâm ~48°) | Dựa 46–49° trong nghiên cứu `[NGUỒN: 5, 7]`; khoảng rộng là `[ƯỚC LƯỢNG]` |
| Chroma C*ab | **18–28** (tâm ~23) | Nghiên cứu ưa thích ~24.7 `[NGUỒN: 7]`; hạ tâm cho Đông Á `[ƯỚC LƯỢNG]` |
| L* (trung bình vùng da, mặt sáng) | 62–75 | `[ƯỚC LƯỢNG]`, tuỳ Monk tone; không ép lên bằng nhau |
| Lệch skin line vectorscope | ≤ ±12° | `[ƯỚC LƯỢNG]` quanh 123° `[NGUỒN: 9]` |
| Mặt vs cổ/tay (ΔE) | ≤ 4 | `[ƯỚC LƯỢNG]` |
| ΔL* da tối đa so với gốc | +8 (cao nhất), +4 (doanh nghiệp) | `[ƯỚC LƯỢNG]` |

---

## 5. Quy định & chính sách gắn nhãn ảnh retouch
- **Na Uy:** từ luật sửa Marketing Act, bắt buộc gắn nhãn với quảng cáo có hình ảnh cơ thể bị chỉnh sửa làm lệch thực tế (thực thi từ 1/7/2022); áp cho nhà quảng cáo, kể cả influencer; có phạt `[NGUỒN: 16, 17]`.
- **Pháp:** từ 2017 yêu cầu ghi "Photographie retouchée" trên ảnh thương mại mà hình dáng/vóc dáng người mẫu bị chỉnh bằng phần mềm `[NGUỒN: 18]`.
- **Việt Nam / Hàn / Nhật / Trung:** chưa kiểm tra trong đợt này — **cần pháp chế rà soát** (đặc biệt luật quảng cáo, mỹ phẩm VN; quy định gắn nhãn nội dung AI/deepfake). Không khẳng định có/không.
- Ứng dụng: khi ngữ cảnh = quảng cáo (id 5, 6) và liquify thân/mặt vượt "xanh", hiển thị nhắc: "Ảnh quảng cáo bị chỉnh dáng có thể cần ghi chú 'ảnh đã chỉnh sửa' ở một số thị trường (Na Uy, Pháp)". Tuỳ chọn xuất metadata XMP "retouched = true" + mức chỉnh.

---

## 6. Trend KR / JP 2025–2026

| Chủ đề | Tóm tắt | Nguồn |
|---|---|---|
| 프로필 사진 KR | Từ celeb mở rộng sang người thường; studio nổi bật bằng concept, ánh sáng, màu; xu hướng biểu cảm tự nhiên, retouch tối thiểu, tông muted/ánh sáng tự nhiên; AI profile nổi lên nhưng "đừng nhìn như AI" | `[NGUỒN: 12, 13]` (bài tạp chí + trang bán hàng, cần coi là tín hiệu) |
| Ảnh cưới KR | Phong cách điện ảnh, váy đính đá, voan; xu hướng mới: nền tự nhiên/phố, nền giấy đơn giản; 87,4% cặp đôi chụp ảnh cưới; iPhone snap ngày càng phổ biến | `[NGUỒN: 19, 20, 21]` |
| 透明感 JP | Da mịn, ánh sáng mềm quanh mặt, màu tổng thể nhẹ, bão hoà thấp, tránh ám xanh lá; retouch tự nhiên đang là chủ đạo | `[NGUỒN: 14, 15]` |
| エモい JP | Màu lờ mờ kiểu film, hạt, viền mềm, tối tổng thể; dải sáng hẹp (đen bị nâng/tối bị mất); cyan/amber cast; hạt film; light leak | `[NGUỒN: 22]` (nội dung chủ yếu từ blog ứng dụng, mang tính quảng bá) |
| 투명 (KR clear skin) | Chưa tìm được nguồn trực tiếp trong đợt này; dựa vào mô tả 透明感 và xu hướng muted `[CHUYÊN GIA]` | — |
| Ảnh cưới JP | Chưa tìm được nguồn chuyên về phong cách ảnh cưới JP; Zexy xác nhận "retouch da, dáng" là một phần dịch vụ chụp cưới kiểu Hàn | `[NGUỒN: 19]` |

Gói preset đề xuất từ trend: `KR Clear Muted`, `JP Toumei`, `JP Emo Film`, `KR Wedding Cinematic Airy`.

## 7. Trend toàn cầu 2026
| Trend | Mô tả | Nguồn |
|---|---|---|
| Pantone CotY 2026 = 11-4201 **Cloud Dancer** (trắng nhẹ) | Phản ứng với quá tải; kết hợp tông trắng-mờ, airy | `[NGUỒN: 23, 24]` |
| Adobe Creative Trends 2026 ("Innovation and authenticity") | Multisensory "All the Feels", "Connectioneering", Surreal Silliness, Local Flavor; nhấn mạnh tính chân thực | `[NGUỒN: 25, 26]` (marketing của Adobe) |
| Flash trực tiếp / digicam / CCD / Y2K | Candid, flash thẳng, hạt, Gen Z, TikTok/Instagram; bộ lọc "AI flash" của Instagram gây tranh cãi vì không giống người thật | `[NGUỒN: 27, 28, 29, 30]` (blog ngành/retailer, số liệu chưa kiểm chứng) |
| Chưa tìm được: báo cáo VSCO 2026 | — | Cần tìm thêm |

→ Preset: `Airy Cloud` (nền trắng mờ, bão hoà thấp), `Flash CCD` (flash thẳng, hạt, bóng đổ cứng, highlight bão hoà), `Candid Film`.

---

## 8. Guardrails (cảnh báo UX)
Tất cả cảnh báo là **không chặn** (dismissible), có nút "Tại sao?" dẫn tới sổ hướng dẫn; có thể tắt theo ngữ cảnh.

| ID | Điều kiện | Mức | Thông báo VI | Thông báo EN |
|---|---|---|---|---|
| G-01 | Smoothing da > ngưỡng ngữ cảnh ×1.3 hoặc độ lệch kết cấu (texture variance) vùng má giảm > 70% `[ƯỚC LƯỢNG]` | Vàng | "Da đang hơi nhựa — hãy giữ lại một ít kết cấu." | "Skin looks plastic — keep some texture." |
| G-02 | Texture variance giảm > 85% | Đỏ | "Da đã mất kết cấu hoàn toàn." | "Skin texture is gone." |
| G-03 | Phóng mắt > 10% / > 15% | Vàng/Đỏ | "Mắt phóng quá {x}% — có thể trông không tự nhiên." | "Eyes enlarged {x}% — may look uncanny." |
| G-04 | V-line/hàm > 8% | Đỏ | "Cằm/hàm chỉnh quá nhiều." | "Jaw reshape too strong." |
| G-05 | ΔL* da > +8 hoặc mặt-cổ ΔE > 4 | Vàng | "Mặt sáng hơn cổ/tay rõ rệt." | "Face noticeably brighter than neck/hands." |
| G-06 | Lệch skin line > 12° (ngoại trừ preset cố ý) | Vàng | "Màu da lệch khỏi đường da — kiểm tra cân bằng trắng." | "Skin tone off the skin line — check white balance." |
| G-07 | Ngữ cảnh doanh nghiệp/CCCD + retouch ≥ 2 hoặc liquify > 0 | Vàng | "Ảnh doanh nghiệp/CCCD nên giữ chân thực." | "Corporate/ID photos should stay true to life." |
| G-08 | Liquify làm cong đường thẳng nền | Vàng | "Đường thẳng nền đang bị cong." | "Background lines are bending." |
| G-09 | Ngữ cảnh quảng cáo + chỉnh dáng vượt xanh | Thông tin | "Một số nơi (Na Uy, Pháp) yêu cầu ghi chú ảnh đã chỉnh." | "Some markets require retouch disclosure." |
| G-10 | Quá nhiều "áp dụng preset hàng loạt" retouch ≥ 2 cho toàn bộ album kỷ yếu | Thông tin | "Mỗi người một khuôn mặt — hãy giảm đồng loạt." | "Batch retouch may homogenise faces." |
| G-11 | Hạt/film cao trên ảnh doanh nghiệp | Nhẹ | "Hạt film không phù hợp ảnh hồ sơ." | "Film grain not suitable for profile photos." |

**Hiệu chỉnh:** mỗi ngưỡng `[ƯỚC LƯỢNG]` cần A/B với ≥ 30 người xem VN trong beta (ảnh gốc / vừa / quá tay), đo "tự nhiên", "đẹp", "tin cậy" để cập nhật JSON.

---

## 9. Việc tiếp theo (open items)
1. Đọc toàn văn các nghiên cứu [5–8] để kiểm tra số liệu; tìm nghiên cứu với người Việt/Đông Nam Á.
2. Thu thập mẫu ảnh VN theo 15 ngữ cảnh để đo thực tế (Lab da, tỉ lệ liquify của sản phẩm thực).
3. Khảo sát 100+ người xem VN về da sáng/hồng/ấm (A/B).
4. Pháp chế: quy định quảng cáo/AI-label VN, KR, JP, CN.
5. Bổ sung nguồn cho VSCO 2026, 투명 skin, ảnh cưới JP, 三庭五眼.

---

## Nguồn
(Chỉ ghi URL đã xuất hiện trong kết quả tìm kiếm; tóm tắt có thể dựa trên đoạn trích, chưa đọc toàn văn.)

1. Retouching & attractiveness (nghiên cứu Nhật, qua preprint) / NCBI: Risk Factors Leading to Preference for Extreme Facial Retouching — https://www.ncbi.nlm.nih.gov/pmc/articles/PMC6985765/
2. Neural correlates of beauty retouching (bioRxiv) — https://www.biorxiv.org/content/10.1101/2020.12.25.424237.full.pdf
3. McGill tóm tắt về mức chỉnh trung bình — https://mcgill.ca/x/inP
4. UConn "Too Hot to Trust" — https://nbcconnecticut.com/news/local/uconn-study-too-hot-to-trust-attractive-trustworthy-mcgloin-kamisher-denes/93925
5. Zeng, Preferred Skin Colour (Leeds thesis) — https://etheses.whiterose.ac.uk/2090/1/PreferredSkinColour_HuanzhaoZeng.pdf
6. Chen et al., JIST — https://library.imaging.org/jist/articles/57/3/art00007
7. CIC 28 (Cao, Luo, Liu, preferred skin tone) — https://library.imaging.org/cic/articles/28/1/art00017 ; thêm https://library.imaging.org/cic/articles/28/1/art00014
8. Frontiers in Psychology (observers Trung Quốc) — https://www.frontiersin.org/articles/10.3389/fpsyg.2022.1044505/full
9. Boris FX/Vegas: Video Scope Settings (skin tone line 123°) — https://cdn.borisfx.com/borisfx/Documentation/vegas/2026/en/content/topics/8-design/video_scope_settings.htm ; Kdenlive — https://docs.kdenlive.org/en/tips_and_tricks/scopes/vectorscope_i_and_q_lines.html
10. Adobe Lightroom Vectorscope — https://helpx.adobe.com/lightroom/desktop/edit-photos/check-color-accuracy-with-vectorscope.html
11. Google, Monk Skin Tone Scale — https://blog.google/innovation-and-ai/products/monk-skin-tone-scale/ ; https://en.wikipedia.org/wiki/Monk_Skin_Tone_Scale
12. Harper's Bazaar Korea (profile photo, 3/2025) — https://www.harpersbazaar.co.kr/article/1879522
13. aimatters.co.kr — https://aimatters.co.kr/?p=31510 ; Kmong — https://kmong.com/gig/506801
14. Canon Japan, 透明感 — https://personal.canon.jp/articles/beginner/glossary/toumeikan
15. WWD Japan (paywall) — https://www.wwdjapan.com/?p=2027844
16. Norwegian Consumer Authority guideline — https://www.forbrukertilsynet.no/english/the-norwegian-consumer-authoritys-guideline-on-labelling-retouched-advertising
17. PetaPixel on Norway law — https://petapixel.com/2021/07/02/not-disclosing-that-a-photo-was-retouched-is-now-illegal-in-norway
18. Lewis Silkin on French law — https://lewissilkin.com/en/Insights/Voulez-vous-retoucher-moi-New-French-law-on-retouching-advertising-images-of-models ; Osborne Clarke — https://marketinglaw.osborneclarke.com/advertising-regulation/new-french-regulation-adds-requirements-retouched-photographs/
19. Zexy (韓国風ウェディング) — https://zexy.net/article/app002302028/ ; https://zexy.net/article/app002309026/
20. Asiae (87% cặp đôi chụp ảnh cưới) — https://view.asiae.co.kr/en/article/2025091709474123797
21. Daum (iPhone wedding snaps) — https://v.daum.net/v/20250620070238471
22. Fotor / app-liv (エモい) — https://www.fotor.com/jp/blog/emotional-photo/ ; https://app-liv.jp/articles/135435/
23. Pantone press release — https://www.pantone.com/articles/press-releases/pantone-announces-color-of-the-year-2026-cloud-dancer
24. NPR — https://www.npr.org/2025/12/04/nx-s1-5632651/pantones-color-of-the-year-2026-white ; Dezeen — https://www.dezeen.com/2025/12/04/lofty-white-cloud-dancer-pantone-colour-of-the-year-2026/
25. Adobe Creative Trends 2026 — https://business.adobe.com/resources/creative-trends-report.html
26. Adobe blog — https://blog.adobe.com/en/publish/2025/12/09/four-creative-trends-define-marketing-2026
27. Stills, Flash On — https://www.stills.com/articles/?p=1307
28. MPB, Y2K digicam guide — https://www.mpb.com/en-us/content/kit-guides/guide-to-y2k-digicam-style-photography
29. Digital Camera World, flash filter — https://www.digitalcameraworld.com/photography/photo-technique/instagrams-retro-flash-filter-is-both-viral-and-controversial-but-im-a-photographer-and-that-retro-flash-look-is-actually-easy-to-create-with-almost-any-camera
30. Dazed, digital cameras trend — https://www.dazeddigital.com/fashion/article/59676/1/digital-cameras-trend-indie-sleaze-miu-miu-tiktok-bella-hadid-instagram-myspace
