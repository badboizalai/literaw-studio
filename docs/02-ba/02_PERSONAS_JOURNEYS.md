# 02 — Personas & User Journeys

| Mục | Nội dung |
|---|---|
| Mục đích | Mô tả 6 persona mục tiêu và hành trình end-to-end (Import → Cull → Edit → Retouch → Batch → Export) với pain point & cơ hội |
| Phạm vi | Photographer VN/châu Á; phục vụ ưu tiên backlog và thiết kế UX |
| Chủ sở hữu | BA/Product + UX |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_BRD.md, 03_USER_STORIES.md, ../05-ux/, ../06-research/ |

> Lưu ý: persona dưới đây là **giả định đại diện** tổng hợp từ research (06-research/01–07), chưa phải dữ liệu phỏng vấn. Cần xác thực bằng ≥ 12 phỏng vấn/khảo sát ở Phase 0 (mục 5).

## 1. Tổng quan 6 persona
| ID | Persona | Tên minh họa | Ưu tiên | Dung lượng/job | Thiết bị điển hình |
|---|---|---|---|---|---|
| P1 | Studio/Ảnh viện Retoucher | Thảo, 27 tuổi, retoucher full-time tại ảnh viện ở TP.HCM | Rất cao | 100–400 ảnh/job, nhiều job/ngày | PC Tier A (RTX 3060, 32GB) hoặc B |
| P2 | Wedding Photographer | Minh, 33 tuổi, wedding photographer, 40 đám cưới/năm | Rất cao | 1.500–3.000 RAW/đám cưới | Laptop Tier B (GTX 1650/RTX 2050, 16GB) |
| P3 | Kỷ yếu Photographer | Hùng, 29 tuổi, chụp kỷ yếu theo mùa (3–6/2025), cổ phục | Cao | 3.000–8.000 ảnh/lớp, nhiều người | PC Tier B, ổ HDD ngoài |
| P4 | Freelance Portrait | Lan, 30 tuổi, chụp chân dung/thương hiệu cá nhân | Cao | 50–200 ảnh/buổi | Laptop Tier B/C (Iris Xe, 16GB) |
| P5 | Travel/Street (Fuji) | Khoa, 35 tuổi, dân văn phòng chụp hobby bằng Fujifilm X-T5 | Trung bình–Cao | 100–500 ảnh/chuyến | Laptop Tier B, màn hình 100% sRGB |
| P6 | Social Creator/Người mới | My, 22 tuổi, sinh viên, đăng Instagram/TikTok/Lemon8 | Trung bình | 10–50 ảnh | Laptop văn phòng Tier C, 8GB |

## 2. Chi tiết persona
### P1 — Thảo, Studio/Ảnh viện Retoucher
- **Bối cảnh:** làm trong ảnh viện cưới/áo dài; nhận RAW từ thợ chụp, giao ảnh khách trong 3–7 ngày. Từng dùng PixCake/DR5 (có thể bản crack), Photoshop.
- **Mục tiêu:** giảm thời gian retouch trên từng ảnh; chất lượng ổn định giữa nhiều retoucher; xử lý batch theo từng người trong ảnh nhóm.
- **Pain points:** PixCake tiếng Trung/subscription; crack mã độc; Photoshop nặng; DR5 phải mở PS; giữa ảnh có nhiều người khó áp setting riêng.
- **Kỳ vọng:** mịn da giữ texture; tự động xóa mụn có duyệt; liquify theo landmark; D&B; nhóm theo người; preset kiểu "冷白皮" cho khách trắng da.
- **Hành vi:** chạy batch qua đêm; dùng bàn phím tắt; ghét "da nhựa" nhưng khách vẫn đòi mịn.
- **Thiết bị:** PC để bàn, GPU rời; ổ NAS. **Tiêu chí thành công:** retouch 100 ảnh ≤ 15 phút (batch).
- **Từ khóa tìm kiếm:** "磨皮", "xóa mụn tự động", "liquify".

### P2 — Minh, Wedding Photographer
- **Bối cảnh:** chụp cưới, tối ưu khối lượng lớn; cull nhanh; giao ảnh theo gói; thường chụp trong nhà với đèn vàng.
- **Mục tiêu:** cull 2.000 ảnh nhanh, đồng bộ look cả đám cưới, chỉnh WB ánh sáng hỗn hợp, xuất web gallery.
- **Pain points:** Lightroom chậm khi ảnh nhiều; subscription; đồng bộ look giữa nhiều camera; ánh sáng vàng làm da cam.
- **Kỳ vọng:** mở thư mục nhanh không catalog; auto sync; match exposure; AI blink filter; export 500 ảnh chạy nền.
- **Thiết bị:** laptop Tier B, SSD ngoài. **Tiêu chí:** cull + sync + export 2.000 ảnh trong 1 buổi tối.

### P3 — Hùng, Kỷ yếu Photographer
- **Bối cảnh:** chụp kỷ yếu cả lớp, cổ phục/áo dài/đồng phục; mùa cao điểm; nhiều học sinh, giao nhanh.
- **Mục tiêu:** xử lý số lượng ảnh cực lớn; preset đẹp "teen", tone Hàn/kem; khách thường là học sinh nên cần tự nhiên.
- **Pain points:** quá nhiều ảnh, nhiều người; áp preset không hợp nhiều tông da; mất nhiều thời gian đặt tên/giao theo lớp.
- **Kỳ vọng:** profile "Kỷ yếu/Cổ phục"; nhóm theo người; đặt tên theo lớp_STT; contact sheet; xuất preset Zalo/Facebook.
- **Thiết bị:** PC Tier B, HDD ngoài. **Tiêu chí:** giao 5.000 ảnh/lớp trong 7 ngày.

### P4 — Lan, Freelance Portrait
- **Bối cảnh:** chụp chân dung thương hiệu cá nhân, chân dung lifestyle; làm việc một mình; cần chất lượng màu và da tốt.
- **Mục tiêu:** tông da đẹp tự nhiên; một look nhất quán; thời gian chỉnh ngắn; học nhanh kỹ thuật mới.
- **Pain points:** subscription; phải học PS để retouch; màu lệch giữa màn hình và in; không có hướng dẫn tiếng Việt chuẩn.
- **Kỳ vọng:** HSL da, tông da preset, mịn da AI, soft-proof, tooltip chi tiết, LUT riêng.
- **Thiết bị:** laptop Tier B/C. **Tiêu chí:** 1 buổi chụp 150 ảnh chỉnh xong < 2 giờ.

### P5 — Khoa, Travel/Street (Fuji)
- **Bối cảnh:** chụp Fujifilm RAF X-Trans, thích film simulation; đăng Instagram/Flickr; thích công thức Kodak-style (Fuji X Weekly).
- **Mục tiêu:** giữ "chất Fuji", làm ảnh có hạt phim, halation; crop IG; không muốn catalog.
- **Pain points:** Adobe demosaic X-Trans có "worms"; film sim không giống JPEG máy; Lightroom nặng.
- **Kỳ vọng:** demosaic X-Trans tốt, film sim, grain/halation, curve fade, soft-proof, duyệt thư mục.
- **Thiết bị:** laptop Tier B. **Tiêu chí:** ΔE film sim so với JPEG máy ≤ 6.

### P6 — My, Social Creator/Người mới
- **Bối cảnh:** chụp bằng điện thoại/camera cũ; theo trend Lemon8/TikTok/Xiaohongshu; chỉnh tone Hàn, kem, "light white".
- **Mục tiêu:** ảnh "ăn trend" nhanh; không cần học kỹ thuật; ngân sách thấp.
- **Pain points:** quá nhiều slider; không biết dùng; tutorial lẫn lộn; app mobile làm da quá nhựa.
- **Kỳ vọng:** One-click, preset hover preview, tooltip dễ hiểu, hướng dẫn trực quan, xuất đúng kích thước mạng xã hội.
- **Thiết bị:** laptop văn phòng Tier C. **Tiêu chí:** từ mở app đến ảnh xuất đầu tiên ≤ 3 phút.

## 3. Ma trận persona × năng lực & GPU tier
| Persona | GPU tier | Cần AI? | Cần batch? | Mức UI mặc định | Tính năng sống còn |
|---|---|---|---|---|---|
| P1 | A/B | Có (mịn da, blemish) | Rất cần | Chuyên sâu | Retouch, nhóm người, batch |
| P2 | B | Có (blink, denoise) | Rất cần | Cơ bản → Chuyên sâu | Folder nhanh, sync, export |
| P3 | B | Một phần | Rất cần | Cơ bản | Preset, nhóm người, đặt tên |
| P4 | B/C | Có | Ít | Cơ bản → Chuyên sâu | HSL da, retouch, soft-proof |
| P5 | B | Ít | Ít | Cơ bản | X-Trans, film sim, grain |
| P6 | C | Ít | Không | One-click | Preset, tooltip, hướng dẫn |

## 4. Hành trình end-to-end (Journey map)
Giai đoạn: **Import → Cull → Edit (Develop) → Retouch → Batch → Export**. Với mỗi persona, ghi hành động, cảm xúc, pain point, cơ hội và US liên quan.

### 4.1 Journey P2 — Wedding (2.000 ảnh)
| Giai đoạn | Hành động | Cảm xúc | Pain point (hiện tại) | Cơ hội (LiteRAW) | US |
|---|---|---|---|---|---|
| Import | Chép thẻ, mở thư mục | 😐 | Lightroom import chậm, catalog nặng | Mở thư mục không catalog, thumbnail < 1 s | US-002, US-004 |
| Cull | Duyệt 2.000 ảnh, gắn sao/cờ | 😣 | Chậm, nhắm mắt khó thấy | Phím tắt nhanh, AI nhắm mắt/mờ, so sánh 2–4 | US-006, US-009, US-008 |
| Edit | Chỉnh WB, tone, look | 🙂 | Ánh sáng hỗn hợp | WB eyedropper, HSL da, preset Amount | US-014, US-034, US-039 |
| Retouch | Mịn da nhẹ, xóa mụn khách chính | 😐 | Phải sang PS | Mịn da Nhẹ/Vừa, spot heal, blemish | US-055, US-061 |
| Batch | Sync look cho cả buổi | 😀 | Sync chậm | Auto sync ≤ 3 s cho 200 ảnh | US-077, US-078 |
| Export | Xuất web 2048px, 500 ảnh | 😐 | Chờ lâu, khoá app | Hàng đợi nền, hủy được | US-081, US-082 |
**Cơ hội ưu tiên:** AI blink; match exposure; export nền.

### 4.2 Journey P1 — Retoucher ảnh viện
| Giai đoạn | Hành động | Cảm xúc | Pain point | Cơ hội | US |
|---|---|---|---|---|---|
| Import | Nhận thư mục từ thợ chụp | 😐 | Tên file lộn xộn | Đặt tên chuẩn, xem metadata | US-011 |
| Cull | Lọc ảnh khách duyệt | 🙂 | — | Cờ/nhãn màu | US-006 |
| Edit | Áp preset ảnh viện, WB | 🙂 | Đồng đều giữa retoucher | Preset chia sẻ, import .xmp | US-038, US-039 |
| Retouch | Mịn da, mụn, liquify, D&B | 😣 | Mỗi ảnh 5–15 phút trong PS | Retouch tích hợp, AI blemish có duyệt, liquify landmark | US-055–US-069 |
| Batch | Nhóm theo người, áp setting riêng | 😣 | PixCake đắt/tiếng Trung | Nhóm theo người, batch retouch | US-079, US-080 |
| Export | Giao khách theo chuẩn | 🙂 | Quên watermark | Preset export, watermark | US-082, US-086 |
**Cơ hội ưu tiên:** guardrail làm đẹp tự nhiên; batch retouch nhanh.

### 4.3 Journey P3 — Kỷ yếu
| Giai đoạn | Hành động | Pain point | Cơ hội | US |
|---|---|---|---|---|
| Import | Nhập thẻ theo lớp | Quản lý dung lượng, đặt tên | Nhập từ thẻ với mẫu tên, checksum | US-004 |
| Cull | Lọc nhanh theo người | Nhiều người | Cờ, lọc, AI | US-006, US-007, US-009 |
| Edit | Preset Tone Hàn/kem/cổ phục | Preset không hợp nhiều da | Profile Kỷ yếu/Cổ phục, gợi ý | US-041, US-047 |
| Retouch | Xóa người thừa, da nhẹ | Nền rối | Xóa vật AI | US-062 |
| Batch | Sync theo nhóm lớp | — | Auto sync | US-078 |
| Export | Đặt tên lớp_STT, contact sheet | Nhiều tệp | Mẫu tên, contact sheet | US-083, US-088 |

### 4.4 Journey P4 — Freelance Portrait
| Giai đoạn | Hành động | Pain point | Cơ hội | US |
|---|---|---|---|---|
| Import | Mở thư mục buổi chụp | — | Folder không catalog | US-002 |
| Cull | So sánh 3 ảnh | Mất nét khó thấy | Compare, zoom đồng bộ | US-008 |
| Edit | HSL da, curve, grade | Tông da lệch | Tông da preset, HSL, soft-proof | US-034, US-035, US-045 |
| Retouch | Mịn da AI, mắt/răng | Học PS | One-click tool, tooltip chi tiết | US-058, US-065 |
| Batch | Sync look | — | Copy/Paste | US-077 |
| Export | sRGB/P3, ICC | Màu không khớp | ICC, soft-proof | US-084 |

### 4.5 Journey P5 — Travel/Street (Fuji)
| Giai đoạn | Hành động | Pain point | Cơ hội | US |
|---|---|---|---|---|
| Import | Mở RAF | Worms ở X-Trans | Demosaic X-Trans tốt | US-001 |
| Cull | Duyệt nhanh | — | Rating | US-006 |
| Edit | Film sim, curve fade, grain | Không giống JPEG máy | Film sim v1, Fade, grain/halation | US-030, US-036, US-072 |
| Retouch | Xóa vật nhỏ | — | Spot heal | US-061 |
| Batch | — | — | — | — |
| Export | Crop 4:5, IG | — | Preset IG/Zalo | US-027, US-085 |

### 4.6 Journey P6 — Social Creator/Người mới
| Giai đoạn | Hành động | Pain point | Cơ hội | US |
|---|---|---|---|---|
| Import | Kéo ảnh vào app | Không biết bắt đầu | Tour, ảnh mẫu | US-098, US-099 |
| Cull | — | — | — | — |
| Edit | Chọn preset tone kem | Quá nhiều slider | One-click, hover preview, tooltip | US-018, US-019, US-040, US-093 |
| Retouch | Mịn da nhẹ | Da nhựa | Guardrail, tooltip dài | US-055, US-066 |
| Batch | — | — | — | — |
| Export | Xuất 4:5 Instagram | Kích thước | Preset mạng xã hội | US-085 |

## 5. Cần xác thực (Research gaps)
| ID | Câu hỏi | Phương pháp | Hạn |
|---|---|---|---|
| RG-01 | Tần suất dùng từng tính năng theo persona | Khảo sát Google Form trong group nhiếp ảnh VN (n ≥ 100) | Phase 0 |
| RG-02 | Mức "da mịn chấp nhận được" theo ngữ cảnh | Thử nghiệm mù A/B ảnh mẫu (n ≥ 30) | Phase 0–2 |
| RG-03 | Giá sẵn sàng chi trả | Van Westendorp (n ≥ 60) | Phase 0 |
| RG-04 | Phân bố GPU/RAM người dùng | Khảo sát + dữ liệu opt-in | Phase 0 |
| RG-05 | Trend màu 2025–26 (nhiều mục [CHƯA KIỂM CHỨNG] trong 07_TREND_VIETNAM.md) | Trend Curator xác nhận bằng ảnh mẫu | Phase 4 |
