# 05 — Trend màu & preset (Việt / Trung / Nhật / Hàn / Film)

> Mức tin cậy: thông tin trend từ social chủ yếu là tutorial lẻ tẻ, **chưa có số liệu thống kê**. Thông số preset bên dưới là **điểm xuất phát do team đề xuất dựa trên đặc trưng thẩm mỹ** — phải được Trend Curator kiểm chứng bằng ảnh mẫu thật thu thập từ social (mục 4).

## 1. Trend đã ghi nhận
| Trend | Thị trường | Đặc trưng | Bằng chứng |
|---|---|---|---|
| **Kodak film (Portra, Gold, Kodachrome)** | Toàn cầu, Fuji users | Da ấm, highlight kem, xanh lá olive | Fuji X Weekly 2026: 6/7 recipe top đầu là Kodak; #1 Reggie's Portra (nền Classic Chrome) |
| Classic Negative, Reala Ace, Nostalgic Neg., Eterna, Acros | Fuji | | Top 2–6 Fuji X Weekly mùa hè 2026 |
| **日系 Nhật trong trẻo** | CN/VN | Trời xanh trong, lá tươi, phơi sáng cao, tương phản thấp, grain nhẹ | 小红书/知乎 tutorial |
| **港风 / Vương Gia Vệ** | CN/VN | Xanh cyan–đỏ/vàng ánh đèn, tối, bão hoà cao, nhoè chuyển động | Nhiều tutorial "[2026]王家卫电影调色" |
| **莫兰迪 Morandi lì xám** | CN | Bão hoà thấp, xám mờ, điện ảnh lạnh, hợp ảnh mưa/đường phố | 小红书 |
| **冷白皮 / 奶油肌** | CN/VN | Da trắng lạnh / da kem mịn, sáng, kiểu "glass skin" Douyin | Trend makeup Douyin 2026 |
| **Tone Hàn (韩系)** | VN/CN | Sáng, pastel, da hồng nhẹ, tương phản thấp, highlight hơi xanh | Lemon8 VN "vibe Hàn", Douyin "古早韩系" |
| **Tone ấm "Spicy Latte"/cam đào** | VN 2026 | Nâu cam, ấm | Trend makeup VN đầu 2026 (tham chiếu màu) |
| Tím lilac/pastel | VN | Tím nhạt | Tinhte |
| **Film-inspired + Glow** | Adobe chính thức | Adobe thêm nhóm preset Film-inspired (Warm Gold, Faded Blue, Deep Sage…) và Glow | Adobe HelpX 2026 |
| Adaptive/AI preset | Toàn cầu | Preset tự thích ứng theo ảnh thay vì áp cứng | Adobe Adaptive Profiles; xu hướng AI |
| Máy ảnh "ra màu sẵn" | Toàn cầu | Film sim Fuji / Creative Look Sony làm giảm nhu cầu chỉnh tay | 知乎 2026 |

**Kết luận sản phẩm:** (1) engine phải mạnh về **film emulation** (profile + LUT + grain + halation + glow); (2) có **Amount slider** cho mọi preset; (3) preset "thông minh": tự cân WB/exposure trước khi áp look; (4) bảo vệ tone da khi áp look (skin-aware LUT).

## 2. Preset khởi điểm (cần kiểm chứng)
| Preset | Temp/Tint | Exp/Contrast | HL/Shadow/W/B | Curve | HSL chính | Grading | Khác |
|---|---|---|---|---|---|---|---|
| Nhật trong trẻo | +3 / +2 | +0.3 / −15 | −30/+30/+10/+15 | nâng black nhẹ | Blue lum −5 sat −10; Green hue +20 sat −15; Orange sat −10 lum +10 | Shadow teal nhẹ | Grain 10 |
| Kem / 奶油 | +8 / +5 | +0.2 / −20 | −40/+25/−10/+20 | fade 10–15 | Orange sat −15 lum +15; Yellow sat −20 | Highlight vàng kem, shadow nâu | Clarity −10 |
| Hàn pastel | −3 / +6 | +0.4 / −25 | −35/+35/+15/+20 | S rất nhẹ, fade | Red/Orange lum +10; Green sat −30 | Highlight xanh nhạt, shadow hồng | Texture −10 |
| Vương Gia Vệ | −10 / −8 | −0.3 / +25 | −20/−10/+10/−15 | S mạnh | Green → teal (hue −30); Red/Orange sat +20 | Shadow teal, highlight vàng | Grain 25, glow |
| Morandi | 0 / 0 | 0 / −20 | −30/+20/0/+25 | fade 20 | Toàn bộ sat −25..−40 | Shadow xám xanh | Grain 15 |
| 冷白皮 (da) | −5 / +3 (mask da) | +0.3 | — | — | Orange sat −25 lum +20; Red sat −10 | Highlight xanh lạnh | Dùng mask skin |
| Kodak Portra-like | +5 / +3 | 0 / −10 | −25/+15/−5/+10 | fade nhẹ | Orange hue +3; Green hue +15 sat −20; Blue hue −5 | Highlight vàng, shadow xanh lá nhẹ | Grain 20, halation nhẹ |

## 3. Schema preset (JSON) đề xuất
```json
{"id":"vn-kem-01","name":"Tone kem","tags":["vn","portrait","warm"],
 "source":{"url":"...","platform":"tiktok","collected":"2026-12-16"},
 "base_profile":"neutral","wb":{"temp":8,"tint":5,"relative":true},
 "tone":{"exposure":0.2,"contrast":-20,"highlights":-40,"shadows":25,"whites":-10,"blacks":20},
 "curve":{"rgb":[[0,15],[64,70],[192,200],[255,250]]},
 "hsl":{"orange":{"h":0,"s":-15,"l":15},"yellow":{"s":-20}},
 "grading":{"shadows":{"h":30,"s":10},"highlights":{"h":50,"s":12},"balance":0},
 "effects":{"grain":10,"clarity":-10},"skin_protect":0.6,"amount_default":100}
```

## 4. Keyword crawl đa ngôn ngữ (cho Trend Curator)
- **VN:** "tone kem", "tone Hàn", "tone film", "preset lightroom", "công thức chỉnh màu", "chỉnh ảnh cưới", "tone Trung Quốc", "tone xanh mint", "chỉnh da trắng hồng".
- **CN:** "调色参数", "LR预设", "ACR预设", "人像精修", "磨皮教程", "中性灰磨皮", "日系调色", "港风调色", "胶片感", "冷白皮", "奶油肌", "新中式人像", "莫兰迪色调", "富士配方".
- **EN:** "lightroom preset trend 2026", "film emulation", "fujifilm recipe", "skin retouch workflow".
- Nền tảng: 小红书, 抖音, B站, 知乎, TikTok (Creative Center), Instagram (#lightroompresets), Facebook group VN, Lemon8, Fuji X Weekly.

## Nguồn
- https://fujixweekly.com/2026/03/31/the-26-most-popular-fujifilm-recipes-of-2026-so-far-first-quarter/
- https://fujixweekly.com/2026/08/03/top-26-most-popular-fujifilm-recipes-of-2026-so-far-summer-edition/
- https://fujixweekly.com/2026/10/08/why-do-fujifilm-photographers-love-kodak-film-simulation-recipes-so-much/
- https://www.zhihu.com/tardis/jm/art/2029681028910912535 ; https://www.zhihu.com/tardis/jm/art/2053283860021039266
- https://www.mirai-skin.com/zh-hans/blogs/news/douyin-makeup-the-chinese-beauty-trend-taking-over-2026
- https://www.lemon8-app.com/discover/ảnh feed instagam tone hàn?region=vn ; https://tinhte.vn/thread/3145708
- https://www.bachhoaxanh.com/kinh-nghiem-hay/huong-dan-trang-diem-tone-am-5-layout-hack-tuoi-don-tet-1589111
- https://helpx.adobe.com/lightroom/desktop/edit-photos/presets.html
