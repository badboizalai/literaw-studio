# 08 — Trend màu & retouch Trung Quốc (đại lục / HK / TW) 2025–2026

> Ngày nghiên cứu: 2026-12-16. Công cụ: WebSearch (standard, 9 truy vấn tiếng Trung). **Hạn chế quan trọng:** WebSearch bị giới hạn US, không truy cập được trực tiếp 小红书/抖音/微博 (thuật toán đóng), nên **không có số liệu lượt xem/like thật**. Phần lớn tham số ACR/LR bên dưới là *điểm khởi đầu theo kiến thức chung, đánh dấu [CHƯA XÁC MINH]*; chỉ các mục có link mới là bằng chứng từ nguồn. Không link site crack.
> Độ tin cậy: **cao** = có ≥1 nguồn trực tiếp; **trung** = nguồn gián tiếp/kết hợp kiến thức chung; **thấp** = chủ yếu kiến thức chung, cần crawl/khảo sát người dùng.

## 1. Phát hiện chính (có nguồn)
| Phát hiện | Nguồn |
|---|---|
| Phong cách 青橙/胶片 nhân văn: tách riêng HSL cam (hue/sat/lum), shadow xanh cyan + midtone vàng ấm, giữ cân bằng ấm-lạnh cho da | https://post.smzdm.com/p/a82zqrk7/ |
| HSL cam là "kênh da": hue hơi đỏ, giảm sat (bớt dầu), tăng lum (sáng da); nén xanh lá tạp | https://www.zhihu.com/tardis/jm/art/2056746333017526727 |
| Thứ tự đúng: ánh sáng trước, màu sau (base exposure → HSL/curve) | https://post.smzdm.com/p/aggdnp26/ |
| Phong cách Vương Gia Vệ: tối, đậm, chủ đạo xanh lá/vàng/đỏ/cyan, sat cao, tương phản mạnh; kỹ thuật: hạ curve R/G, S-curve kênh Blue (ACR) | https://www.bilibili.com/read/cv18849888/ ; thêm: https://www.jb51.net/photoshop/625024.html (quy trình 港风写真 LR+PS, chưa đọc tham số) |
| Warm-teal portrait: exposure +0.65, contrast −10, dựng "bộ khung" ấm-cyan bằng curve | https://www.zhihu.com/tardis/jm/art/2054265432626959211 |
| 日系清新: bắt đầu bằng exposure cao/hơi over, chỉnh xanh lá–đỏ–cam–vàng để có "日系绿" + 奶油肌; blue primary hue lệch cyan cho "通透"; highlight cyan nhạt, shadow ấm, sat rất thấp | https://www.zhihu.com/tardis/jm/art/2054931856416682053 ; https://www.zhihu.com/tardis/jm/art/2000685278893987475 |
| Phim ngày u ám: nâng điểm đen (không để đen chết), nén màu tạp xanh lá/lam/tím để nhân vật không bị nền át | https://www.zhihu.com/tardis/jm/art/2053283860021039266 |
| Maillard (美拉德) = tông nâu (chocolate, hạt dẻ, caramel) bắt đầu từ thu 2023, còn kéo dài; Pantone 2025 = Mocha Mousse | https://www.chinadaily.com.cn/a/202507/05/WS686887e0a31000e9a573a4c1.html ; https://www.news.cn/fashion/20250911/20d3a2602b6b4be89ecc99539a40ed09/c.html |
| 新中式 nhiệt độ cao (báo cáo 艺恩 về trang điểm, có chủ đề "新中式写真") | https://www.163.com/dy/article/L3EP3D860516DSFN.html (chỉ mức đề cập, tiêu đề/nội dung cần xác nhận) |
| Mẫu hiệu ứng CCD: grain, vignette,漏光, chromatic aberration, scanline, date stamp | https://apps.apple.com/cn/app/analog-story-editor-%E7%85%A7%E7%89%87%E5%92%8C%E8%A7%86%E9%A2%91%E7%BC%96%E8%BE%91%E5%99%A8/id1286985193?uo=4 |
| Meitu AI "闪光灯模式" (flash) lan truyền 6/2025; VSCO Capture 2025 (filter trước khi chụp) | https://today.line.me/tw/v2/article/yz9mBwE ; https://www.36kr.com/p/3413677088755072 |
| Tiêu chí nghiệm thu ảnh viện: chất da, độ tự nhiên màu da (không "ăn" saturation trang điểm), màu quần áo không lệch, chi tiết tóc; lỗi:磨皮quá nặng "búp bê sứ/nhựa", tóc dính cục | https://m.tech.china.com/hea/articles/20260615/202606151893592.html ; https://www.csdn.net/article/2026-06-18/162107032 (bài đánh giá, có tính quảng cáo) |

## 2. Bảng phong cách (20)
Tham số: Temp/Tint là *tương đối* (delta), thang LR. [CHƯA XÁC MINH] = ước lượng, cần golden-image test.

| # | Tên CN / VN / EN | Mô tả look | Hợp | KHÔNG hợp | Xử lý da | Tham số gợi ý | Tín hiệu & link | Tin cậy |
|---|---|---|---|---|---|---|---|---|
| 1 | 日系清新 / Nhật tươi sáng / Japanese fresh | Sáng, hơi over, sat thấp, bóng mờ nhẹ, xanh lá hơi cyan, highlight cyan nhạt | Ngoại cảnh ban ngày, chân dung nhẹ, cafe, du lịch, kỷ yếu | Ảnh tối/đêm, da sẫm, concept đậm | Mịn nhẹ, giữ texture, da hồng nhạt | Exp +0.5..+0.8, contrast −15, shadows +30, blacks +15; Temp −3, Tint −3; HSL: green hue→cyan −10 sat −25; orange lum +10 sat −10; blue hue→cyan; highlight cyan nhạt [CHƯA XÁC MINH] | 追色手记58, 知乎 (links §1) | trung |
| 2 | 港风/王家卫 / Phong cách HK / HK-Wong Kar-wai | Tối, đậm, xanh lá-cyan + đỏ ấm, tương phản cao, grain, ánh neon | Đêm, neon, phố cũ, concept retro, cosplay HK | Ảnh cưới sáng, trẻ em, da cần "trong" | Giữ texture, hơi dầu/ấm, không mịn quá | Contrast +20, blacks −10, shadows −; curve R/G hạ, Blue S-curve; HSL: green→teal, red sat +15; grading shadow teal (h≈180), highlight vàng-cam; grain 25 | bilibili cv18849888; jb51 625024 | trung |
| 3 | 胶片感 / Cảm giác phim / Film look | Fade, đen nâng, grain, màu hơi lệch (xanh bóng, ấm highlight) | Mọi chủ đề đời thường, street, travel | Ảnh thương mại cần màu chuẩn | Giữ pores, halation nhẹ | Blacks +20, fade curve đen →15; grain 20–30; shadow teal / highlight vàng; sat −10 | zhihu 2056746333017526727, 2053283860021039266 | cao |
| 4 | 新中式 / Tân Trung Hoa / Neo-Chinese | Màu trầm: đỏ son, xanh ngọc, vàng đất, nâu gỗ; nền sạch, hơi tối, nhã | Hanfu cách tân, trà đạo, kiến trúc cổ, ảnh cá nhân cao cấp | Nền neon, filter quá sat | Da trong nhưng ấm, tránh trắng xanh | Contrast +10; sat chung −10; red sat −10 hue +5; yellow→hơi nâu; grading shadow xanh ngọc nhạt [CHƯA XÁC MINH] | 163.com L3EP3D860516DSFN (đề cập) | thấp |
| 5 | 韩系 / Hàn / Korean (tone Hàn) | Sáng, mát nhẹ, pastel, da trắng hồng, nền sạch | Chân dung studio/cafe, idol-style | Concept trầm, outdoor nắng gắt | Da mịn tự nhiên, trắng, hồng má | Exp +0.3, Temp −3, orange lum +15 sat −10; red hue +5; highlight lạnh hồng | xem 05_TREND_COLOR.md | trung |
| 6 | 冷白皮 / Da trắng lạnh / Cool-fair skin | Da trắng hơi xanh-hồng, ít vàng, "trong" | Chân dung, beauty, mùa đông | Tông ấm/Maillard; da sẫm tự nhiên (không ép) | Mask da; giảm vàng, đều màu | Temp −5..−8 (mask da); orange sat −25 lum +20; yellow sat −20; red hue +5; không làm da xanh xám | zhihu 2056746333017526727 (logic HSL cam) | trung |
| 7 | 奶油肌 / Da kem / Creamy skin | Da mịn, sáng ấm nhẹ, sat thấp, highlight mềm | Ảnh chân dung ấm, cưới trong nhà | Da quá dầu, nắng gắt | Mịn vừa, highlight dịu, giữ thể khối | Orange sat −15 lum +15; yellow sat −20; highlights −30; clarity −10; Temp +5 | zhihu 2054931856416682053 | trung |
| 8 | 氛围感 / Có "hồn" / Atmospheric | Ánh sáng định hướng, bokeh, fog/haze, sương, backlight; kể chuyện bằng ánh sáng | Hoàng hôn, backlight, cảnh đêm | Ảnh studio phẳng | Nhẹ, giữ shadow trên mặt | Dehaze −, mask radial nâng sáng chủ thể, glow (clarity −), grain nhẹ | tín hiệu mạng xã hội, chưa có link | thấp |
| 9 | 多巴胺 / Dopamine / Dopamine colors | Màu rực, sat cao, tương phản màu (cam-hồng-xanh-vàng) | Thời trang, street, du lịch, kids | Chân dung nghiêm túc | Giữ da tự nhiên, protect skin khi tăng sat | Vibrance +30, sat +10; da skin_protect cao | chưa có link | thấp |
| 10 | 美拉德 / Maillard / Maillard | Nâu caramel/socola, ấm, sat vừa, đỏ-cam-nâu | Thu-đông, cafe, Tết, đồ nâu | Nền xanh/lạnh | Da ấm, đều, tránh cam gắt | Temp +10; orange sat −5; yellow→cam hue −10; grading shadow nâu đỏ, highlight vàng kem; sat xanh −30 | chinadaily WS686887e0a31000e9a573a4c1; news.cn 20250911 | cao (xu hướng); thấp (tham số) |
| 11 | 莫兰迪 / Morandi / Morandi | Sat thấp, xám ấm lạnh, pastel đục | Ảnh nội thất, flat-lay, chân dung tối giản | Ảnh cần năng lượng | Mịn nhẹ, da lì | Sat −30 toàn; fade 20; xem 05_TREND_COLOR.md | 05_TREND_COLOR.md | trung |
| 12 | 森系 / Rừng / Forest-girl | Xanh lá dịu, sáng, bóng cây, nắng lọc | Công viên, rừng, váy dáng bay | Trong nhà/studio | Mịn nhẹ, hơi tươi | Green hue +, sat −10 lum +; Temp +2; shadows +20 | zhihu 2054931856416682053 (nền 日系绿) | trung |
| 13 | 清冷感 / Lạnh lùng thanh tao / Cool-detached | Tông lạnh xanh xám, sat thấp, tương phản vừa, ánh nhìn xa | Chân dung nghệ thuật, mùa đông, mưa | Cười tươi, tông ấm | Da tái nhạt, ít hồng | Temp −10; sat −15; orange lum +10; shadow teal; highlight xanh nhạt | chưa có link | thấp |
| 14 | 纯欲风 / Thuần dục / "Pure-desire" soft-sensual | Ấm hồng nhẹ, glow, mềm, da sáng bóng nhẹ, sương mờ | Chân dung nữ, boudoir nhẹ, nền phòng | Trẻ em, ảnh trang trọng | Mịn glow, giữ highlight | Highlights +, clarity −15, orange lum +12, red sat +5, Temp +4 | chưa có link | thấp; nhạy cảm văn hóa — chỉ dùng tên tham chiếu, UI đặt tên "Mềm hồng" |
| 15 | 法式 / Pháp / French chic | Màu dịu, be-kem-xám, tương phản mềm, film nhẹ | Cafe, phố, váy trắng | Neon | Da tự nhiên | Sat −15; Temp +3; fade 10 | chưa có link | thấp |
| 16 | 复古CCD / CCD retro / Retro CCD | Flash trực tiếp, hơi xanh-magenta, grain, vignette, date stamp, chromatic aberration | Bạn bè, street đêm, cosplay nhẹ | Ảnh ký/ảnh cưới trang trọng | Giữ da gốc, flash tạo bóng | Contrast +15, highlights clip nhẹ, Tint +5, grain 25, vignette −15; hiệu ứng: scanline, date | App Store Analog Story (link §1); tmtpost 7100468 | trung |
| 17 | 电影感 / Cinematic | Tỉ lệ 2.35:1, shadow teal, highlight cam, tương phản vừa | Concept, street đêm, cưới sáng tạo | Ảnh cần màu chuẩn | Giữ texture | Teal/Orange grading; blacks +; contrast +10; crop 2.39:1 | smzdm aeo3x6qq | trung |
| 18 | 青橙 / Teal-Orange | Da cam, nền cyan, tách lớp rõ | Street, nhân văn, du lịch | Da có vấn đề màu; ảnh cần "trong" | Bảo vệ cam trên da | Shadow cyan, midtone vàng ấm, orange hue/sat/lum chỉnh riêng | smzdm a82zqrk7 | cao |
| 19 | 黑金 / Đen-vàng / Black-gold | Nền đen, highlight vàng ấm, sang, tương phản mạnh | Chân dung low-key, studio, sản phẩm sang | Ảnh vui tươi | Da ấm-bóng, mờ nhẹ | Blacks −20; highlights vàng (h≈45); sat lọc về vàng/đen; vignette | chưa có link | thấp |
| 20 | 古风/汉服 / Cổ phong-Hán phục / Hanfu | Nền cổ, đỏ-xanh ngọc-vàng, lụa, ánh sáng mềm; thường kết hợp dựng hình + hậu kỳ nặng | Địa điểm cổ, đền, tre | Nền hiện đại, neon | Da sứ trắng, mịn, nhưng tránh mặt nạ | Red hue +, sat −5; green→jade; contrast +; dehaze nhẹ | chưa có link | thấp |

**Lưu ý thị trường:** 小红书/抖音 thay đổi nhanh theo tháng; nên dùng "Trend Curator" (crawl hợp pháp qua API chính thức/nhập tay) thay cho dữ liệu tĩnh.

## 3. Chuẩn retouch (影楼)
| Chủ đề | Nội dung | Nguồn | Tin cậy |
|---|---|---|---|
| Phân loại | 商业精修 (nặng, 10h+/ảnh với D&B tay) vs 轻修 (nhẹ, giữ tự nhiên); AI batch để làm base rồi duyệt tay | https://www.jb51.net/photoshop/483520.html | cao |
| 中性灰磨皮 & 双曲线 | Cùng gốc D&B pixel-level: layer xám 50% / 2 curve (sáng-tối) để chỉnh thể khối; tốn thời gian | https://www.jb51.net/photoshop/483520.html | cao |
| 高低频 | Tách tần số: blur low (đến khi lỗ chân lông vừa mất, cấu trúc mặt còn), high = texture bằng Apply Image; sửa màu ở low, sửa vết ở high | https://www.zcool.com.cn/article/ZMTY2ODQ0NA==.html ; https://www.zcool.com.cn/article/ZMTY3NDk2OA==.html | cao |
| Thuật toán PixCake | Blog giải thích thuật toán 中性灰/高低频 (chỉ tóm tắt) | https://www.bilibili.com/opus/450725593305181029 | trung |
| 三庭五眼 | 三庭: tóc–mày, mày–đáy mũi, đáy mũi–cằm ≈ 1:1:1; 五眼: bề rộng mặt ≈ 5 chiều dài mắt, khoảng giữa 2 mắt = 1 mắt. Chỉ là *tham chiếu để hỗ trợ*, không ép (nguy cơ mất đặc trưng/ethnic) | https://www.perfectcorp.com/zh-cn/business/blog/general/facial-thirds-detector (nguồn thương mại) | trung |
| Liquify | Adobe Face-Aware Liquify: slider nose/mouth/jaw/face width — chỉ dùng biên độ nhỏ | https://www.adobe.com/br/learn/photoshop/web/face-aware-liquify | cao |
| Tiêu chí nghiệm thu | Chất da, màu da tự nhiên, màu đồ không lệch, chi tiết tóc | https://m.tech.china.com/hea/articles/20260615/202606151893592.html | trung |
| Lỗi hay gặp | 磨皮quá = "búp bê sứ/nhựa" (塑料感), 假面; tóc dính; liquify bẻ lưng/nền cong; đồng nhất da làm mất chiều | csdn 2026-06-18 (ở trên); ảnh viện | trung |
| Tông da chuẩn | Thống nhất cổ-mặt, bỏ vàng/xám, trong; 妆容保护 bảo vệ màu son/phấn khi mịn | ifanr 1622188 (美图云修) | trung |

**Đề xuất cho LiteRAW:** (1) skin pipeline chia tần số (low/high) + mask BiSeNet; (2) slider "Giữ texture" mặc định ≥ 60; (3) cảnh báo "plastic-skin" qua metric độ lệch phương sai high-freq (xem 05); (4) liquify có giới hạn ±; (5) preset da riêng cho 冷白皮 / 奶油肌 vs tông trung tính.

## 4. Công cụ/app/plugin CN (chỉ tính năng, KHÔNG link crack)
| Tool | Loại | Tính năng (đã xác minh = có link) | Link |
|---|---|---|---|
| 像素蛋糕 PixCake | App độc lập | AI 追色 (trích màu từ ảnh mẫu), thay trời, tinh chỉnh dáng chân, "像素助手" agent, RAW engine 16-bit; ¥19.9/tháng, ¥198/năm | https://apps.apple.com/cn/app/id6743614900 ; https://cj.sina.com.cn/articles/view/7624285856/1c6715ea002002dz2o (quảng cáo) |
| 美图云修 Pro 7.0 | App/SaaS | Preset smart một chạm, 多人肤色统一, 妆容保护, tìm kiếm toàn cục, so sánh; hiệu suất +79%, RAW +98% (do hãng công bố) | https://www.ifanr.com/1622188 ; https://itiger.com/news/2524286137 ; https://www.woshipm.com/evaluating/6144876.html |
| 美图秀秀 / 醒图 / 美颜相机 | App mobile | Filter + AI 闪光灯 (6/2025), beauty slider đại chúng | https://today.line.me/tw/v2/article/yz9mBwE |
| 魔镜修图 (đánh giá) | AI batch | Phân vùng da/ngũ quan/tóc/áo, giữ lỗ chân lông | https://m.tech.china.com/hea/articles/20260615/202606151893592.html |
| StartAI, 稿定, 一键精修插件 | PS plugin/web | **Chưa tìm thấy nguồn xác minh trong lượt này** — xem 03_CHINESE_TOOLS.md | — |
| Perfect Corp (玩美移动) | SaaS B2B | Face proportions / thirds detector API | https://www.perfectcorp.com/zh-cn/business/products/face-proportions |

## 5. Khuyến nghị
1. Preset gốc nên gắn `context` + `avoid_context` (đã có trong presets_cn.json).
2. UI hiển thị tên VI trước; CN/EN trong tooltip để học thuật ngữ.
3. Cần task crawl/khảo sát: 小红书 #调色 / #胶片感, 抖音 hot search (có thể dùng API chính thức hoặc nhập tay), B站 "追色手记".
4. Đánh dấu rõ preset "tham chiếu thị trường" ≠ "chuẩn".

## Nguồn
- https://post.smzdm.com/p/a82zqrk7/ ; https://post.smzdm.com/p/aeo3x6qq/ ; https://post.smzdm.com/p/aggdnp26/ ; https://post.smzdm.com/p/ae6km7kk/ ; https://post.smzdm.com/p/a95z2g7p/
- https://www.zhihu.com/tardis/jm/art/2056746333017526727 ; …/2054265432626959211 ; …/2054931856416682053 ; …/2000685278893987475 ; …/2053283860021039266
- https://www.bilibili.com/read/cv18849888/ ; https://www.bilibili.com/opus/450725593305181029 ; https://www.bilibili.com/read/cv50569651
- https://www.jb51.net/photoshop/483520.html ; https://www.jb51.net/photoshop/625024.html
- https://www.zcool.com.cn/article/ZMTY2ODQ0NA==.html ; https://www.zcool.com.cn/article/ZMTY3NDk2OA==.html
- https://www.chinadaily.com.cn/a/202507/05/WS686887e0a31000e9a573a4c1.html ; https://www.news.cn/fashion/20250911/20d3a2602b6b4be89ecc99539a40ed09/c.html ; https://www.163.com/dy/article/L3EP3D860516DSFN.html
- https://www.ifanr.com/1622188 ; https://itiger.com/news/2524286137 ; https://www.woshipm.com/evaluating/6144876.html
- https://apps.apple.com/cn/app/id6743614900 ; https://m.tech.china.com/hea/articles/20260615/202606151893592.html ; https://www.csdn.net/article/2026-06-18/162107032
- https://today.line.me/tw/v2/article/yz9mBwE ; https://www.36kr.com/p/3413677088755072
- https://www.perfectcorp.com/zh-cn/business/blog/general/facial-thirds-detector ; https://www.adobe.com/br/learn/photoshop/web/face-aware-liquify
