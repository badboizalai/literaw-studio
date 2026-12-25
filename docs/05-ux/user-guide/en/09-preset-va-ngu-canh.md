---
title: Presets and context
order: 9
keywords: [preset, xmp, lut, context, amount, partial preset, preset pack]
---
# Presets & context

## Using presets {#preset}
1. Pick a preset in the left panel, or use accent-insensitive search, source filters (System / User / Pack), favourites, and folders.
2. Hover over a preset to preview it quickly on the current photo without changing history.
3. Click to apply; press `Ctrl+Z` to undo. A preset only overwrites sliders in the selected groups.
4. Enable **Preserve skin** at 50–70% for strong colour presets.

## Preset amount {#amount}
1. Drag **Preset amount** from **0% to 200%**:
   - **0%**: returns to the exact photo state before applying the preset.
   - **70–80%**: recommended range to keep natural skin tones.
   - **100%**: matches the preset as designed.
   - **Above 130%**: shows a non-blocking warning because colours and skin tones can shift strongly.
2. Consecutive Amount changes within 3 seconds merge into a single history step; you can still adjust Amount after closing and reopening the photo.
3. If you manually edit a slider belonging to the applied preset (or undo past it), the Amount card becomes **detached** and disabled.

## Partial presets {#ap-mot-phan}
1. Open **Parameter groups** on the preset card to apply only the groups you want (for example **Colour** or **Tone** only, leaving **Crop** untouched).
2. **Tone**, **Colour**, **Look & LUT**, **Detail**, and **Effects** are selected by default when present in the preset.
3. **White balance**, **Retouch**, **Optics**, and **Crop aspect** are **off by default** to prevent unintended overwrites; tick them explicitly when needed.

## Choosing the right context {#ngu-canh}
| Context | Suggested tones | Notes |
|---|---|---|
| Wedding / pre-wedding | Cream, Korean, peach, film | Bright, smooth skin tones |
| Documentary wedding | Natural colour, subtle film | Minimal retouch |
| Graduation / yearbook | Korean, cream, Japanese, vintage | High volume; use Sync |
| Ao dai / Tet | Festive red-gold, cream, peach | Protect red tones |
| Studio portrait / beauty | Douyin, Korean, cream | Stronger retouch |
| Cafe / lifestyle | Cream, warm brown, film | |
| Travel | Japanese, mint, film, peach | |
| Street | Kodak film, Morandi | |
Choose a profile in **Shooting context**, or enable **Auto-detect context**. Suggestions are only starting points; final taste depends on you and your client.

> **Note:** built-in tones are starting points based on trend research; always verify on your actual photo.

## Importing .xmp presets and LUTs {#nhap-xmp-lut}
1. Choose **Presets > Import**, then select an `.xmp` file (Lightroom/Camera Raw) or a folder.
2. For `.cube` LUTs: **Colour profile > LUT > Import**.
3. Some Adobe-specific settings may not map; the app reports any skipped items.

## Saving your own preset {#luu-preset}
1. Finish editing a photo, then choose **Presets > Save current settings**.
2. Enter a name, pick a folder, and select which parameter groups to include (crop coordinates, masks, retouch layers, and photo metadata are never saved).
3. The new `.literaw-preset.json` file is saved in your user folder and appears immediately in the list.

## Preset packs (.literaw-pack) {#goi-preset}
1. Choose **Install preset pack** and select a `.literaw-pack` file on disk.
2. Packs with a valid publisher signature show **Verified**; unsigned or invalidly signed packs show **Unverified source** and require confirmation before installing.
3. When exporting a pack that references a user LUT, the app asks for confirmation before embedding the LUT.
4. Choose **Uninstall preset pack** to remove only the pack's files without touching your user presets.
