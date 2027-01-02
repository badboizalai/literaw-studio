---
title: Skin retouching
order: 6
keywords: [skin smoothing, blemishes, wrinkles, dark circles, whitening, dodge burn, heal, clone]
locale_status: draft
---
# Skin retouching

## Remove objects and blemishes {#xoa-vat-the}
1. **Heal** (`H`): click a blemish, dust spot or small mark. The source is picked automatically; choose a manual source if nearby pixels do not match.
2. **Clone** (`C`): Alt-click to sample, then paint over the target. Pick a source with similar brightness and texture.
3. **Classic object removal** (`R`): paint over the object. Split large areas into several small passes; complex backgrounds may show seams.
4. **Auto-detect blemishes**: scans facial skin using multiscale contrast heuristics (default sensitivity 50) while keeping moles, scars and freckles by default. The overlay encodes status by shape (filled circle = selected, hollow circle = unselected, triangle = kept by default). Press **Tab** to move through proposals, **Space** to toggle a spot, then click **Apply blemishes** to commit in one History step and adjust **Blemish heal amount** as needed.
Adjust brush size with `[` and `]`. Use feather and opacity to blend the repair into the image. Compare before and after with Backslash; use Undo to reverse a retouch edit.

## Face analysis {#phan-tich-khuon-mat}
1. In **Retouch**, click **Analyse Faces**.
2. Faces are listed largest first. Press **Tab** to move between face boxes, then **Enter** to select one. A label indicates if a face is too small or tilted.
3. Enable **Show landmarks** or press **Shift+L** to inspect outlines and landmarks. The overlay is for viewing only.

Face analysis runs on your computer and does not identify anyone.

## Group photos {#anh-nhom}
For a yearbook or crowded wedding photo, enable **Group Photo** before clicking **Analyse Faces**. The deeper scan may take longer. Up to the 32 largest faces receive landmarks. Select the main face before retouching.

## When no face is detected {#khi-khong-tim-thay-mat}
Try enabling **Group Photo** if faces are small or far away. Low light, a tilt over 60°, or an obstruction can cause a face to be missed. Create a manual mask with the brush if needed.

## Skin smoothing {#lam-min-da}

In **Retouch > Skin**, click **Analyse faces**. Select a face to apply a level to that face. With no selection, the automatic level applies to eligible faces.

| Level | Mode | Strength | Keep texture | D&B |
|---|---|---:|---:|---:|
| Light | High-pass | 20 | 85 | 0 |
| Medium | High-pass | 35 | 70 | 30 |
| High (studio) | Frequency separation | 50 | 55 | 50 |

The profile can lower the automatic smoothing strength. **Turn off auto smoothing** removes the automatic layers in the selection. Use **Enable smoothing layer** to switch the current layer off and back on.

- **High-pass** softens small variations and preserves pores. Try 20–40 strength.
- **Frequency separation** lets you tune the low band (broader unevenness) and high band (fine variations) separately. The separation radius runs from 0.5 to 2.0.
- **Neutral gray** uses D&B to balance local light and shade. Adjust scale, burn weight and contour to suit the photo.

Use **Before/After** to split the image, or hold Backslash to peek at the photo before retouching. On percentage sliders, the arrow keys change 1 point and Shift+arrow changes 10. The panel reports when a face is skipped for size or low mask confidence. When opening a saved AI smoothing layer, the viewer falls back to Frequency separation.

## Keep texture {#giu-ket-cau}

TRS is the ratio of cheek texture after editing to cheek texture before editing. A ratio of 1.00 means the measured texture is retained. If pores fade at 100% zoom, raise **Keep skin texture** or reduce **Smoothing strength**. Check the full photo to see how the edited area blends in.

## Dodge & Burn {#dodge-burn}

Select **Dodge brush** or **Burn brush**, then paint on the image. Start at 2% flow (adjustable from 0.5% to 10%). The brush is limited to skin by default. Undo one stroke at a time with **Ctrl+Z**. Press **Esc** while the image is focused to leave the brush.

## Observation overlay {#lop-quan-sat}

Turn on **D&B observation overlay** to inspect light and shade on a gray background. With the button focused, press **Space** or **Enter** to toggle it. The status appears below the buttons. The overlay is viewer-only and leaves editing history and exports unchanged.

## Even skin tone {#deu-mau-da}

**Even skin tone** softens red-yellow blotches and balances chroma across forehead, cheeks, nose and chin while preserving facial lightness and shape.

- **Even skin tone amount** (0–100): typically 30–70.
- **Keep cheek flush** (0–100, default 40): retains natural rosy warmth on the cheeks.
- **Match face and body** (0–100, default 0): shifts neck and nearby body skin toward facial skin colour, fading with distance below the chin. When a reliable body or neck mask is unavailable or multiple faces are present, the adjustment falls back to face only and shows an info notice.

## Redness reduction {#khu-do}

**Redness reduction** softens diffuse redness and fine vessels on facial skin while keeping luminance intact and leaving lips and the background untouched.

- **Redness reduction amount** (0–100): typically 20–60. Automatic clamping prevents skin from turning grey.
- **Keep cheek flush (redness)** (0–100, default 40): preserves natural rosy warmth on the cheeks while reducing redness elsewhere.

## Skin tone {#tong-da}

**Skin tone** defaults to **Keep original tone** and changes only when you explicitly choose a preset. Every preset is an **aesthetic choice**, not a beauty benchmark or ranking of skin tones. Shifts are relative to each subject's original skin across all skin tones and stay within hue, chroma, lightness and face-to-neck safety caps. Only presets that have passed skin-tone fairness and visual review gates are offered for new selection; previously saved presets remain openable and adjustable.

| Preset | Reference name | Relative direction |
|---|---|---|
| **Keep original tone** (`keep`) | — | No colour or lightness shift (default). |
| **Bright cool skin** (`cool_white`) | 冷白皮 / cool-fair | Slight brightening, cooler hue, slightly lower chroma. |
| **Bright warm skin** (`warm_white`) | 暖白皮 / warm-fair | Slight brightening, gently warmer hue, very slightly lower chroma. |
| **Cream skin** (`cream`) | 奶油肌 / cream | Gentle brightening, slight warmth, lower chroma and softer skin highlights. |
| **Honey skin** (`honey`) | 蜜糖肌 / honey | No brightening, warmer hue and slightly richer chroma. |

Use the arrow keys in the skin tone radio group, **Skin tone amount** (0–100) for strength, and **Apply skin tone to** (**Face and neck/body** or **Face only**) to keep face and neck consistent.

## Advanced skin controls {#da-nang-cao}
**Remove blemishes & Blemish cover**: remove spots (Sensitivity 50), then use Blemish cover (60–90) for dark marks. Leave a little texture for a natural result.
**Wrinkle reduction**: Amount 30–50; do not remove wrinkles entirely.
**Dark circles**: adjust **Dark circle reduction** (typically 30–50) to brighten within a ceiling and restore chroma toward the subject's own cheek colour while preserving texture. Skipped automatically when neither cheek provides a valid reference.

## Common problems {#loi-thuong-gap}
- **Plastic-looking skin**: lower Amount and increase Texture preservation; a warning appears.
- **Face and neck have different colours**: use **Match face and body** in Even skin tone or keep **Face and neck/body** selected in Skin tone.
- **Cool cast after brightening**: lower **Skin tone amount** or switch back to **Keep original tone**.
- **A beauty mark disappeared**: deselect it in the Find blemishes list.
