# 06 — Ma trận tính năng (MVP → v1 → v2)

| Module | MVP (POC) | v1 | v2 |
|---|---|---|---|
| Định dạng | RAW Fuji (RAF, X-Trans), Sony ARW, Canon CR3, Nikon NEF, DNG; JPEG/TIFF/PNG | HEIF/AVIF, WebP | Pixel Shift, HDR/Pano merge |
| Duyệt ảnh | Folder browser, embedded JPEG, sao/cờ | So sánh 2–4 ảnh, lọc nhắm mắt/mờ (AI) | Tether |
| Basic | WB, Exp, Contrast, HL/Sh/W/B, Texture/Clarity/Dehaze, Vib/Sat | Auto tone AI | |
| Màu | Curve, HSL 8 kênh, Color Grading 3-way, profile camera, LUT .cube | Film sim library, skin-aware look | Calibration |
| Preset | Đọc/ghi JSON + **import .xmp Lightroom/ACR**, Amount 0–200 | 50 preset trend VN/CN/JP/KR/film | Preset thích ứng (AI) |
| Mask | Brush, linear, radial, luminance/color range | AI subject/sky/person, face parsing (skin/eyes/lips/hair) | Depth mask |
| Retouch | Heal/clone, mịn da high-pass có mask da | Auto blemish, 中性灰/D&B tự động, trắng răng, sáng mắt, đều màu da, quầng thâm | Makeup AI |
| Hình dạng | Crop/straighten, lens correction | Face-aware liquify (mắt, mặt, mũi, cằm) | Body (eo, chân), Upright |
| Effects | Grain, vignette | Glow/halation, light rays, light leak | Lens blur |
| Detail | Sharpen, NR cổ điển | AI denoise (ONNX DirectML) | Super resolution |
| Batch | Copy/paste/sync, export JPEG/TIFF | Nhóm theo người (giống PixCake), watermark | Trợ lý lệnh ngôn ngữ tự nhiên |
| Perf | Preview pyramid, GPU wgpu | Tile export, cache node | |
