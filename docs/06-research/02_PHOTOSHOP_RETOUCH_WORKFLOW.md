# 02 — Photoshop: quy trình retouch & tool không thể thiếu

## Pipeline retouch chân dung cao cấp (chuẩn ngành)
| Bước | Kỹ thuật | Tool PS | Cách tái hiện trong app |
|---|---|---|---|
| 1 | Dọn ảnh | Spot Healing, Healing Brush, Clone Stamp, Content-Aware Fill / Remove tool | Heal (PatchMatch/Poisson) + AI inpaint (LaMa, ONNX) |
| 2 | Làm sạch da (mụn, thâm, lỗ chân lông to) | Heal trên layer trống, Frequency Separation (FS) | Auto-heal: detect blemish → inpaint (giống Retouch4me Heal) |
| 3 | Đều màu/chuyển sắc da | FS: làm trên lớp **Low frequency** | Blur có mask da (face parsing) |
| 4 | Giữ texture | FS: lớp **High frequency** giữ nguyên | Tách band bằng Gaussian/guided filter |
| 5 | Dodge & Burn (D&B) | 2 lớp Curves (sáng/tối) + mask, brush mềm flow ~1% | D&B tự động = so sánh luminance cục bộ với bản blur |
| 6 | Tạo khối (contour) | D&B lớn (global), Portrait volumes | Slider "Tạo khối" dựa vào landmark |
| 7 | Mắt, răng, môi | Dodge, Hue/Sat, Sharpen | Mask từ face parsing (mắt/răng/môi) |
| 8 | Dáng mặt/thân | **Liquify** (Face-Aware Liquify) | Warp mesh theo landmark (106/468 điểm) |
| 9 | Màu/tone cuối | Curves, Selective Color, Color Lookup (LUT), Camera Raw Filter | Engine preset + LUT |
| 10 | Hiệu ứng | Glow/Orton, light rays, grain, sharpening output | Module Effects |

**Nguyên tắc quan trọng (nguồn: Fstoppers, Creative Bloq, Pratik Naik):**
- FS dùng cho đặc điểm *lớn*, D&B cho đặc điểm *nhỏ*; kết hợp cả hai cho kết quả tốt nhất.
- Lỗi hay gặp: lạm dụng FS → da "nhựa"; quên D&B; không lấy mẫu thường xuyên.
- D&B có thể làm lệch màu → cần lớp sửa màu (hue/sat) đi kèm.
- Mẹo phổ biến trên Douyin: "磨皮" 3 bước = nhân đôi layer → Invert → blend Vivid Light → **High Pass** → Gaussian Blur → mask. (Đây là thuật toán "保留细节磨皮", dễ code: `out = base + mask*(blur(highpass_inverted))`.)

## Tool "không thể thiếu" cho app (rút gọn từ PS)
1. Layer + mask (tối giản: tối đa N layer điều chỉnh, không phải PS đầy đủ)
2. Brush (size/hardness/flow), eraser mask
3. Heal / Clone / Remove (AI)
4. Làm mịn da (3 mức: tự nhiên / vừa / mạnh) + giữ texture
5. Che khuyết điểm tự động (blemish)
6. D&B tự động + tay
7. Liquify + Face-aware (mắt to, mặt V-line, mũi, cằm, cổ) + Body (eo, chân dài)
8. Làm trắng răng, sáng mắt, xoá đỏ mắt/mạch máu mắt, đều màu da
9. Curves / Selective Color / LUT
10. Luminosity mask ("vùng sáng", "đường sáng") — xem dưới
11. Glow / Orton / Light rays / Lens blur
12. Sharpen output, resize, export web/print

## "Vùng sáng / đường sáng" = Luminosity masks & light effects
- **Luminosity mask** (Lights 1–4, Darks 1–4, Midtones, Zones): chọn vùng theo độ sáng để chỉnh riêng. Panel phổ biến: **Lumenzia** (Greg Benz, có bản LITE miễn phí), **TK8/TK9** (Tony Kuyper, UXP). Rất phổ biến với ảnh phong cảnh. → App: mask "Range luminance" + preview zones, chi phí tính toán rất thấp.
- **Hiệu ứng ánh sáng (光效/光线/丁达尔 god rays/漏光 light leak/光晕 glow)**: plugin kiểu Oniric Glow, Knoll Light Factory; Trung có "PS光影博士". → App: radial blur từ điểm nguồn sáng trên mask vùng sáng = god rays; bloom (threshold + Gaussian pyramid) = glow; overlay texture light leak.

## Đối chiếu Gaussian dải thô R01
- Ở σ = 200 px, bộ lọc Young–van Vliet (1995) lệch năng lượng 56,0578 %; tháp trung bình 2×2 sâu bảy tầng lệch 6,2549 % và có năng lượng phần dư phụ thuộc pha xung.
- [CHG-0079](../../specs/changes/CHG-0079-r01-gaussian-accuracy/proposal.md) chốt bộ lọc CPU Van Vliet–Young–Verbeek (1998) bậc 4, q khớp phương sai σ². Ở σ = 200 px, phép đo phổ cho sai khác năng lượng 0,4644 % và năng lượng phần dư 0,0031 %. Cả hai chỉ số phải ≤ 1 % so với Gaussian rời rạc chuẩn hóa ở mọi σ sử dụng. T-R01-08 đo GPU trên nhiều pha xung trước khi chốt phương án.
- Nguồn toán học: [bài báo 1998, §3 và bảng 1](https://www.fit.vut.cz/person/ibarina/public/papers/VlietYoungVerbeek1998.pdf) và [Getreuer 2013, phương trình 45–47](https://www.ipol.im/pub/art/2013/87/article.pdf#page=15).

## Nguồn
- https://fstoppers.com/photoshop/dodge-and-burn-versus-frequency-separation-which-better-581270
- https://fstoppers.com/photoshop/common-frequency-separation-mistakes-which-will-ruin-your-retouching-results-30913
- https://www.creativebloq.com/photography/retouch-images-frequency-separation-5132640
- https://site.creativelive.com/class/art-business-high-end-retouching-pratik-naik/lessons/retouching-workflow-frequency-separation-continued
- https://gregbenzphotography.com/lumenzia ; https://goodlight.us/writing/TK8/tk8.html
- https://fstoppers.com/reviews/review-oniric-glow-digital-artists-dream-plugin-604296
- https://www.douyin.com/video/7618158645477461275 (tutorial 磨皮 high-pass)
