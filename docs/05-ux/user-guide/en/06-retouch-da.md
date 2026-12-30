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

## Smooth skin {#lam-min-da}
1. Open **Retouch > Skin**. Click **Analyse Faces** or use the brush to create a skin mask.
2. Choose a **Smoothing mode**:
| Mode | Use it for | Suggested amount |
|---|---|---|
| Natural | Documentary weddings and everyday photos | 30–50 |
| Medium | Portraits and yearbooks | 40–60 |
| Strong | Beauty and advertising | 50–70, Texture preservation 30–50 |
3. Adjust **Texture preservation** to keep pores visible (30–60).
4. Check at 100% **and** at fit-to-screen. If skin looks plastic, lower the Amount.
> **Recipe – Yearbook portrait:** Medium 50, Texture preservation 45, Even skin tone 50, Blemish cover 70.

## Advanced skin controls {#da-nang-cao}
**Remove blemishes & Blemish cover**: remove spots (Sensitivity 50), then use Blemish cover (60–90) for dark marks. Leave a little texture for a natural result.
**Wrinkle reduction**: Amount 30–50; do not remove wrinkles entirely.
**Dark circles**: Amount 40–60; avoid pale streaks.
**Even skin tone**: Amount 40–70 to address red or yellow patches and differences between face and neck.
**Whitening**:
- *Cool whitening* (Douyin style): Amount 20–40; it can look blue-grey.
- *Warm whitening* (Korean style): Amount 20–40; keeps a peachy tone.
**Neutral-grey Dodge & Burn** shapes the face without shifting colour.
1. Create a neutral-grey layer.
2. Use a soft brush at 1–3% flow.
3. Brighten the bridge of the nose and cheekbones; darken the sides of the jaw.
4. Or click **Auto D&B / Face shaping** (20–40).

> **Recipe – Clean beauty (Douyin):** Strong 60, Texture preservation 40, Cool whitening 25, light neutral-grey D&B.
> **Recipe – Natural bride:** Natural 40, Blemish cover 60, Warm whitening 20, Dark circles 40.

## Common problems {#loi-thuong-gap}
- **Plastic-looking skin**: lower Amount and increase Texture preservation; a warning appears.
- **Face and neck have different colours**: use Even skin tone or extend the mask down the neck.
- **Blue cast after whitening**: reduce Cool whitening and use Warm whitening.
- **A beauty mark disappeared**: deselect it in the Find blemishes list.
