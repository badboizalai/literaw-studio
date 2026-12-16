# 01 — Lightroom / Camera Raw: tool & setting photographer dùng nhiều nhất

> Ghi chú: Chưa có khảo sát công khai nào xếp hạng *từng tính năng* theo tần suất dùng (Shotkit chỉ khảo sát việc chọn phần mềm). Thứ tự ưu tiên dưới đây là **tổng hợp từ tài liệu Adobe + tutorial phổ biến + kinh nghiệm ngành**. Nên xác nhận lại bằng khảo sát nhỏ (Google Form gửi group nhiếp ảnh VN).

## Bối cảnh thị trường
- Khảo sát Shotkit (657 photographer): **58% dùng Lightroom**. Lý do lớn nhất để *không* dùng là **gói subscription (56%)** → cơ hội cho app nhẹ, mua đứt. Đối thủ thay thế được nhắc nhiều nhất: Capture One.
- Adobe 2026: Lightroom Classic 15.5–16.0 thêm Adaptive Profiles, slider Variance cho Point Color, công cụ xoá người (People removal), Reflection Removal, AI depth mapping, preset nhóm "Film-inspired", slider Feather/Edge cho mask. Lightroom desktop (11/2026) có hiệu ứng Glow và panel Favorites (tự chọn control hay dùng). **Hướng đi rõ ràng: AI mask + look phim + glow.**

## Bảng ưu tiên tính năng (Tier S = bắt buộc MVP)
| Tier | Nhóm | Tool / setting | Ghi chú triển khai |
|---|---|---|---|
| S | Profile | Camera profile (Adobe Color/Standard, Fuji film sim, Sony Creative Look…), DCP/ICC | Bắt chước film sim = profile + LUT |
| S | Basic | White Balance (Temp/Tint), Exposure, Contrast, Highlights, Shadows, Whites, Blacks | Làm trong linear/scene-referred, tone-map sau |
| S | Presence | Texture, Clarity, Dehaze, Vibrance, Saturation | Clarity = local contrast (guided filter/bilateral pyramid) |
| S | Tone Curve | Parametric + Point curve, kênh RGB riêng | Trend film = nâng điểm đen (fade) |
| S | HSL / Color Mixer | 8 dải màu × Hue/Sat/Lum, Point Color | **Quan trọng nhất cho tone da châu Á** (Orange/Red) |
| S | Color Grading | 3-way Shadows/Midtones/Highlights + Blending/Balance | Teal-orange, tone kem, tone Hàn |
| S | Detail | Sharpening (Amount/Radius/Detail/Masking), Noise Reduction | AI denoise ở tier A |
| S | Optics | Lens profile correction, Chromatic Aberration, Vignette | lensfun DB |
| S | Geometry | Crop/Straighten, Upright (auto vertical) | |
| S | Masking | Brush, Linear/Radial gradient, **Select Subject, Select Sky, People (skin, eyes, lips, hair…)**, Range (Luminance/Color) | AI mask = khác biệt lớn nhất của LR hiện đại |
| S | Heal | Spot heal / clone / content-aware remove | |
| S | Preset & Sync | Preset (có Amount 0–200), Copy/Paste, Sync, Auto | Amount slider rất được ưa chuộng |
| A | AI | Denoise AI, Raw Details, Super Resolution | ONNX model |
| A | Effects | Grain, Vignette post-crop, **Glow/Halation**, Lens blur (depth) | Theo trend film |
| A | Batch | Export preset, watermark, resize, đặt tên | |
| B | HDR/Pano merge, Tethering, Calibration panel, Virtual copies, Snapshot | v2 |
| C | Catalog/Library nặng, Map, Book, Slideshow, Print | **Bỏ** để giữ nhẹ |

## Quy trình làm việc chuẩn của photographer (Lightroom/ACR)
1. Import → cull (chọn ảnh, gắn sao/cờ) → áp profile + lens correction.
2. WB → Exposure → tone (Highlights/Shadows/Whites/Blacks) → curve.
3. HSL (chỉnh da: Orange Hue/Sat/Lum; trời: Blue; lá: Green/Yellow).
4. Color Grading → look/preset (kéo Amount).
5. Mask cục bộ: làm sáng mặt, tối nền, làm trời, làm mịn da (Texture/Clarity âm trên mask skin).
6. Detail: denoise + sharpen. Crop.
7. Sync cho cả series → sang Photoshop retouch kỹ ảnh chọn (xem `02`).
8. Export.

## Camera Raw (ACR) khác gì Lightroom?
Cùng engine xử lý; ACR là cổng vào Photoshop (Filter > Camera Raw Filter dùng cả cho ảnh không RAW). Người Trung dùng nhiều kiểu "ACR 预设" (preset .xmp) bán theo bộ — app của ta nên **đọc được file .xmp preset của Lightroom/ACR** (định dạng XMP/XML công khai) để tái sử dụng hệ preset sẵn có của người dùng → lợi thế chuyển đổi rất lớn.

## Nguồn
- https://shotkit.com/photo-editing-software-survey/
- https://helpx.adobe.com/lightroom-classic/desktop/introduction-to-lightroom-classic/whats-new.html
- https://helpx.adobe.com/lightroom-cc/using/whats-new.html
- https://helpx.adobe.com/lightroom/desktop/edit-photos/presets.html
