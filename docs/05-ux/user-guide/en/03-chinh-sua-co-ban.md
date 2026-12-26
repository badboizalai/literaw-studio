---
title: Basic editing
order: 3
keywords: [exposure, white balance, contrast, highlights, shadows, clarity, profile, lut, demosaic, crop]
locale_status: draft
---
# Basic editing

## Choose a working mode {#che-do-su-dung}
At the top of the right panel, choose **One-touch**, **Basic**, or **Advanced**. Start with One-touch or Basic; use Advanced when you need curves, HSL, or advanced masks. Your edits are kept when you change modes.

## Profiles and LUTs {#profile-va-lut}
1. For RAW photos, choose a **Camera profile** before making other edits:
   - **VN Neutral** (`vn_neutral`): the default portrait profile, with natural skin tones and accurate colour.
   - **VN Portrait Soft** (`vn_portrait_soft`): softer skin transitions and gentler highlights.
   - **Camera Matrix** (`camera_matrix`): uses the camera's DNG calibration matrix directly, without a LUT.
2. Adjust **Profile intensity** (0–200%) to reduce or strengthen the selected profile.
3. To add a look, choose a **LUT** (`.cube`) and set **LUT amount** to 40–80%.
4. Do this first: changing the profile after extensive editing can shift colours.

### Camera profiles, DCP, and wide-gamut displays {#profile-may-anh-dcp-wide-gamut}
- **Import DCP…** loads a DNG Camera Profile (`.dcp`) file from your computer for RAW photos. Use only DCP files you calibrated yourself or are licensed to use; LiteRAW does not include third-party DCPs. An embedded `ProfileToneCurve` is ignored in favour of LiteRAW's tone mapping (DRT), so results may differ slightly from other software.
- **Wide-gamut displays**: LiteRAW processes internally in linear Rec.2020 and converts output for your display (sRGB, Display P3, or your monitor's ICC profile). Choose **sRGB** for web and social media; choose **Display P3**, **AdobeRGB-compatible (1998)**, or **Rec.2020** for wide-gamut display or print workflows.

## White balance {#can-bang-trang}
1. Choose a **White balance mode**:
   - **As Shot** uses the white balance recorded in the RAW file.
   - **Auto** analyses the scene and suggests Temperature and Tint.
   - **Custom** or **WB Presets** offer quick choices for common light sources (Daylight 5500 K, Cloudy 6500 K, Shade 7500 K, Tungsten 2850 K, Fluorescent 3800 K, Flash 5500 K).
2. Use the **White balance picker** (eyedropper) and click a neutral white or grey area that is not clipped. Press `Esc` to cancel.
3. Adjust **Temperature** (2000–50000 K, with a perceptually smooth mired scale across 2000–12000 K): move toward yellow for warmer or blue for cooler.
4. Adjust **Tint** gently, within ±10.
> **Recipe – Naturally warm skin:** Temperature +5, Tint +4.

## Exposure and tone {#phoi-sang-va-tone}
- **Exposure (EV)** sets overall linear brightness before tone mapping.
- **Highlight recovery** restores clipped colour channels in RAW photos:
  - **Off** / **Clip** leaves highlights as they are or clips them at white.
  - **Opposed** uses unclipped channels to rebuild colour and detail in bright areas (sky, white clothing) while reducing magenta edges.
- **Tone method** chooses how Highlights and Shadows are calculated:
  - **Auto** balances speed and quality for your hardware.
  - **Guided filter** is fast and smooth, with minimal halos around high-contrast edges.
  - **LLF (Local Laplacian)** gives the highest local tonal fidelity at a higher processing cost.
- **Auto tone** suggests a starting point for Exposure and tone sliders without over-lifting an intentionally low-key photo.

## Light and dark tones {#tong}
Work in this order:
1. Set **Exposure** for the overall brightness (the skin should look right).
2. Lower **Highlights** by −20 to −60 to recover sky or white clothing.
3. Raise **Shadows** by +20 to +50 to reveal a backlit face.
4. Set **Whites / Blacks** as the brightest and darkest limits; turn on clipping warnings (`J`) to avoid clipping.
5. Fine-tune **Contrast** last.
6. Add detail or colour with **Texture, Clarity, Dehaze, Vibrance, and Saturation**. For portraits, try Texture −10 to −20 and Clarity −5 to −15.
> **Recipe – Bright cream tone:** Exposure +0.3, Contrast −20, Highlights −40, Shadows +25, Whites −10, Blacks +20, Clarity −10.
> These are starting values based on the Cream Tone preset research. {recipe=cream_bright}

> **Recipe – Soft bright portrait:** Exposure +0.3, Contrast −10, Shadows +25, Clarity −10.
> These are starting values. {recipe=portrait_soft_bright}

## Detail and optics {#chi-tiet-quang-hoc}
- **Texture & Clarity** control fine detail (skin pores, fabric) and midtone local contrast. Enable **Protect skin on Texture** to halve positive Texture/Clarity strength on skin tones; negative smoothing values are unaffected.
- **Dehaze** reduces outdoor haze; negative values add a soft, dreamy glow.
- **Sharpening**: Amount 40–60, Radius 1.0, Detail 20, Masking 50 (hold Alt to preview the mask).
- **Noise reduction**: Luminance 10–40; Colour 20–30. For very high ISO, try **AI denoise** at 30–60%.
- **Optics**: enable *Lens correction* and *Remove chromatic aberration* (Auto).

### What is demosaicing and when should you change it? {#demosaic}
Each pixel on a RAW sensor records only one colour (red, green, or blue). **Demosaicing** reconstructs all three colour channels for each pixel before edits are applied. In **Advanced** mode, **Demosaic method** lets you choose:
- **Auto (recommended)**: fast while you drag sliders, then automatically switches to high quality at 100% zoom and on export.
- **RCD (Fast, balanced)**: a good all-rounder for Bayer sensors (Sony, Canon, Nikon, and others), with crisp edges and few colour artefacts.
- **HQ (High detail)**: maximises fine detail on Bayer sensors and reduces zippering or colour moiré on fabric and architecture (the legacy `amaze` ID in older edit files is treated as an alias for `hq`).
- **Markesteijn 1-pass / 3-pass**: designed for **Fujifilm X-Trans** sensors. **3-pass** is sharpest on foliage, hair, and architecture, but takes longer than 1-pass.
Only switch from **Auto** if inspection at 100% reveals colour moiré on fabric or architecture, or if you want to lock an algorithm for a large print.

## Crop and straighten {#crop}
1. Click the **Crop** icon (or press Shift+C) and choose an **Aspect ratio** (4:5 for Instagram, 3:2 original).
2. Use **Straighten** by dragging along the horizon.
3. For architecture, click **Auto vertical**.
Avoid cropping too close to a person's head or feet.

## Common problems {#loi-thuong-gap}
- Clipped photo: lower Highlights or Exposure and check the warning.
- Skin looks grey after increasing Contrast: try the Tone Curve instead.
- Photo looks flat after raising Shadows too far: bring them back to +20 and add a little Contrast.
