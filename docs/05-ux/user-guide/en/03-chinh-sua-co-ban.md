---
title: Basic editing
order: 3
keywords: [exposure, white balance, contrast, highlights, shadows, clarity, profile, lut, demosaic, crop]
locale_status: draft
---
# Basic editing

## Profiles and LUTs {#profile-va-lut}
1. For RAW photos, choose a **Camera profile** before making other edits:
   - **VN Neutral** (`vn_neutral`): default portrait profile with natural skin tones and accurate colour.
   - **VN Portrait Soft** (`vn_portrait_soft`): softer skin transitions and gentler highlights.
   - **Camera Matrix** (`camera_matrix`): direct base rendering from the camera's DNG calibration matrix without a LUT.
2. Adjust **Profile intensity** (0–200%) to dial back or strengthen the selected profile.
3. To add a style: pick a **Colour LUT** (`.cube`) and set **LUT amount** to 40–80%.
4. Do this first, because changing the profile after heavy edits shifts colours significantly.

### Camera profiles, DCP, and wide-gamut monitors {#profile-may-anh-dcp-wide-gamut}
- **Import DCP…**: load a DNG Camera Profile (`.dcp`) file from your computer for RAW photos. Only use DCP files you calibrated yourself or are licensed to use; LiteRAW does not bundle third-party DCPs. Any embedded `ProfileToneCurve` in a DCP is ignored in favour of LiteRAW's tone mapping (DRT), so results may differ slightly from other RAW editors.
- **Wide-gamut displays**: LiteRAW processes internally in linear Rec.2020 and adapts output to your display (sRGB, Display P3, or your monitor ICC profile). Export in **sRGB** for web and social media, or choose **Display P3**, **AdobeRGB-compatible (1998)**, or **Rec.2020** for wide-gamut workflows.

## White balance {#can-bang-trang}
1. Choose a **White balance mode**:
   - **As Shot**: uses the white balance recorded in the RAW file.
   - **Auto**: analyses the scene and suggests Temperature and Tint.
   - **Custom** or **WB Presets**: quick presets for common light sources (Daylight 5500 K, Cloudy 6500 K, Shade 7500 K, Tungsten 2850 K, Fluorescent 3800 K, Flash 5500 K).
2. Use the **White balance picker** (eyedropper) and click a neutral white or grey area that is not clipped (press `Esc` to cancel).
3. Fine-tune **Temperature** (2000–50000 K, perceptually uniform mired scale across 2000–12000 K): slide warmer (yellow) or cooler (blue).
4. Adjust **Tint** gently within ±10.

## Exposure and tone {#phoi-sang-va-tone}
- **Exposure (EV)** sets overall linear brightness before tone mapping.
- **Highlight recovery**: rescues clipped channels in RAW photos:
  - **Off** / **Clip**: leaves highlights untouched or clips at white.
  - **Opposed**: uses unclipped channels to reconstruct highlight colour and detail (sky, white clothing) while suppressing magenta casts.
- **Tone method**: selects how Highlights and Shadows are computed:
  - **Auto**: balances speed and quality for your hardware.
  - **Guided filter**: fast and smooth with minimal haloing around high-contrast edges.
  - **LLF (Local Laplacian)**: highest local tonal fidelity at higher compute cost.
- **Auto tone**: suggests a balanced starting point for Exposure and tone sliders without over-lifting intentional low-key shots.

## Detail and optics {#chi-tiet-quang-hoc}
- **Texture & Clarity**: control fine detail (skin pores, fabric) and mid-tone local contrast. Enable **Protect skin on Texture** to halve positive Texture/Clarity strength on skin tones (negative smoothing values are unaffected).
- **Dehaze**: removes atmospheric haze or, at negative values, adds a soft dreamy glow.
- **Sharpening**: Amount 40–60, Radius 1.0, Detail 20, Masking 50 (hold Alt to preview the mask).
- **Noise reduction**: Luminance 10–40; Colour 20–30; for very high ISO use **AI denoise** 30–60%.
- **Optics**: enable *Lens correction* and *Remove chromatic aberration* (Auto).

### What is demosaicing and when to change it {#demosaic}
Each pixel on a RAW sensor records only one colour (Red, Green, or Blue). **Demosaicing** reconstructs all three colour channels per pixel before your edits run. In **Advanced** mode, **Demosaic method** lets you choose:
- **Auto (recommended)**: fast preview while dragging sliders, automatically switching to high quality at 100% zoom and on export.
- **RCD (Fast, balanced)**: strong all-rounder for Bayer sensors (Sony, Canon, Nikon, etc.) with crisp edges and low colour artefacts.
- **HQ (High detail)**: maximises fine detail on Bayer sensors and reduces zippering or colour moire on fabrics and architecture (the legacy `amaze` id in older sidecars is kept as an alias for `hq`).
- **Markesteijn 1-pass / 3-pass**: built for **Fujifilm X-Trans** sensors; **3-pass** is sharpest on foliage, hair, and architecture at the cost of extra processing time.

Only switch away from **Auto** when inspecting at 100% reveals colour moire on fine patterns, or when you want to lock a specific algorithm for large prints.
