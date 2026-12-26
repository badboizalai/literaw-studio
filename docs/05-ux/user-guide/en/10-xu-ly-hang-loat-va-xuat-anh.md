---
title: Batch processing and exporting
order: 10
keywords: [sync, batch, export, resize, sRGB, watermark, naming]
locale_status: draft
---
# Batch processing & exporting

## Batch processing {#hang-loat}
**Workflow for 200 yearbook photos with similar lighting**
1. Carefully edit **one representative photo** (white balance, tone, preset).
2. Select all photos (Ctrl+A), then **Sync** (Ctrl+Shift+S).
3. Choose what to sync: white balance, tone, colour; **exclude Crop and Mask**.
4. Use **Batch exposure balancing** if the photos have different brightness.
5. Review a few representative photos and adjust any outliers individually.
6. Retouch only the photos selected by the client.
**Apply a preset to all**: select the photos, choose a preset, set Amount to 70–80%.
**Batch rename**: pattern `{ten}_{so:3}` → Khach_001.

## Exporting photos {#xuat-anh}
1. Select a photo and click **Export** (Ctrl+E).
2. Choose a preset:
| Purpose | Settings |
|---|---|
| Web/Facebook/Zalo | sRGB, 2048 px long edge, JPEG 85 |
| Instagram | sRGB, 1350 px portrait, JPEG 85 |
| Client delivery | sRGB, full size, JPEG 90–95 |
| Print | Adobe RGB/lab profile, 300 dpi, JPEG 95 or TIFF |
3. Enable **Output sharpening** (Screen: Medium).
4. **Watermark**: opacity 30–50%, bottom-right corner.
5. **Metadata**: remove GPS when sharing publicly.
6. Choose a folder and click **Export photos**. You can cancel while export is in progress.

## Common problems {#loi-thuong-gap}
- Dull colours on the web: the export may use Adobe RGB; switch to sRGB.
- Soft photo when enlarged beyond original size: do not upscale beyond the original dimensions.
- Cannot write the file: check write permissions and available disk space.
