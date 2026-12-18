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

### Camera profiles, DCP, and wide-gamut monitors
- **Import DCP…**: load a DNG Camera Profile (`.dcp`) file from your computer for RAW photos. Only use DCP files you calibrated yourself or are licensed to use; LiteRAW does not bundle third-party DCPs. Any embedded `ProfileToneCurve` in a DCP is ignored in favour of LiteRAW's tone mapping (DRT), so results may differ slightly from other RAW editors.
- **Wide-gamut displays**: LiteRAW processes internally in linear Rec.2020 and adapts output to your display (sRGB, Display P3, or your monitor ICC profile). Export in **sRGB** for web and social media, or choose **Display P3**, **AdobeRGB-compatible (1998)**, or **Rec.2020** for wide-gamut workflows.

## Detail and optics {#chi-tiet-quang-hoc}
- **Sharpening**: Amount 40–60, Radius 1.0, Detail 20, Masking 50 (hold Alt to preview the mask).
- **Noise reduction**: Luminance 10–40; Colour 20–30; for very high ISO use **AI denoise** 30–60%.
- **Optics**: enable *Lens correction* and *Remove chromatic aberration* (Auto).

### What is demosaicing and when to change it
Each pixel on a RAW sensor records only one colour (Red, Green, or Blue). **Demosaicing** reconstructs all three colour channels per pixel before your edits run. In **Advanced** mode, **Demosaic method** lets you choose:
- **Auto (recommended)**: fast preview while dragging sliders, automatically switching to high quality at 100% zoom and on export.
- **RCD (Fast, balanced)**: strong all-rounder for Bayer sensors (Sony, Canon, Nikon, etc.) with crisp edges and low colour artefacts.
- **HQ (High detail)**: maximises fine detail on Bayer sensors and reduces zippering or colour moire on fabrics and architecture (the legacy `amaze` id in older sidecars is kept as an alias for `hq`).
- **Markesteijn 1-pass / 3-pass**: built for **Fujifilm X-Trans** sensors; **3-pass** is sharpest on foliage, hair, and architecture at the cost of extra processing time.

Only switch away from **Auto** when inspecting at 100% reveals colour moire on fine patterns, or when you want to lock a specific algorithm for large prints.
