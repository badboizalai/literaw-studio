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

## Beauty warnings {#canh-bao-lam-dep}

Beauty warnings help identify edits that may look unnatural. They do not block work or change settings automatically. Each warning shows its measurement, current threshold, and context. Choose **Why?** to open this section.

| Warning | Meaning and what to try |
|---|---|
| G-01 — Skin texture reduced | Smoothing or reliable texture is beyond its limit. Reduce smoothing or restore texture. |
| G-02 — Skin texture too low | Very little skin texture remains. Reduce smoothing or choose **Restore texture**. This replaces G-01 for the same face. |
| G-03 — Eyes reshaped too much | Eye enlargement exceeds the context threshold; red severity starts above 12%. Reduce eye size to the shown limit. |
| G-04 — Face shape changed | Jaw, nose, mouth, or face displacement exceeds a threshold. Reduce reshaping. |
| G-05 — Skin tone mismatch | The face brightens beyond its threshold or face-to-neck colour difference grows. Reduce skin brightening. |
| G-06 — Skin tone off axis | Skin tone is over 12° from the skin line. Check white balance; this rule skips intentional colour presets and neon contexts. |
| G-07 — Corporate photo retouch | Retouch level or liquify may make the photo less true to life. Reduce the edits. |
| G-08 — Background lines bend | Liquify bends straight lines behind the subject. Reduce distortion or enable **Protect lines**. |
| G-09 — Consider disclosing edits | Check disclosure rules where the image is used. This is a neutral reminder, not a legal conclusion. |
| G-10 — Batch retouch sync | A sync changed retouch on at least 10 eligible graduation photos. Review the report and consider reducing sync strength. |
| G-11 — Film grain in profile photo | Grain exceeds the corporate context threshold. Consider reducing it. |
| G-12 — Bright eyes or teeth | Eye or tooth brightness, or iris contrast, is beyond its limit. Reduce whitening or brightening. |
| G-13 — Identity features changed | Identity drift, asymmetry, or identity limits exceed a threshold. Reduce reshaping. |

**Return to natural** applies the current context defaults. **Reduce to limit** changes only parameters related to the warning. The app previews changes and records each action as one history step. **Dismiss** hides the warning for the current session without changing the photo.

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
1. Choose **Presets > Import .xmp preset** to pick one or more `.xmp` files (Lightroom/Camera Raw), or **Import .xmp folder** for a whole folder; you can also drag and drop `.xmp` files directly onto the preset list.
2. If a preset with the same name already exists, LiteRAW asks whether to **Replace** it or **Keep both**. Imported presets show the **Imported from .xmp** badge on the preset card.
3. **Reading the import report:** the report dialog summarises counts and groups settings into four tabs: **Mapped** (direct equivalents), **Approximated** (scales that differ slightly between Lightroom and LiteRAW, such as tone sliders or HSL hue centres), **Unsupported** (Adobe-specific items such as Camera Profiles, proprietary Look tables, and local masks), and **Other** (unknown, clamped, invalid, or informational items). Use **Copy report** to copy a plain-text summary without file paths.
4. For `.cube` LUTs: **Colour profile > LUT > Import**.

## Saving your own preset {#luu-preset}
1. Finish editing a photo, then choose **Presets > Save current settings**.
2. Enter a name, pick a folder, and select which parameter groups to include (crop coordinates, masks, retouch layers, and photo metadata are never saved).
3. The new `.literaw-preset.json` file is saved in your user folder and appears immediately in the list.

## Preset packs (.literaw-pack) {#goi-preset}
1. Choose **Install preset pack** and select a `.literaw-pack` file on disk.
2. Packs with a valid publisher signature show **Verified**; unsigned or invalidly signed packs show **Unverified source** and require confirmation before installing.
3. When exporting a pack that references a user LUT, the app asks for confirmation before embedding the LUT.
4. Choose **Uninstall preset pack** to remove only the pack's files without touching your user presets.
