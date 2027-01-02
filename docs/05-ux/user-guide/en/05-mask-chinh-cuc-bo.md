---
title: Masks and local adjustments
order: 5
keywords: [mask, subject, sky, gradient, brush, luminosity]
locale_status: draft
---
# Masks and local adjustments

## Mask types {#cac-loai-mask}
| Mask | Shortcut | Use it for |
|---|---|---|
| Brush | K | Any area: face, hands, or a small part of the background |
| Linear gradient | M | Sky, lower background, or window light |
| Radial gradient | Shift+M | Brightening a face or creating a manual vignette |
| Subject (AI) | — | Isolating the main person or object |
| Sky (AI) | — | Adjusting the sky |
| Background (AI) | — | Darkening or softening the background |
| Skin / Hair (AI) | — | Retouching skin or adding shine to hair |
| Luminance / Colour | — | Selecting a particular brightness range or colour |
Each mask has **Feather** and **Density**, plus **Add/Subtract** and **Invert** (Ctrl+I) controls.

## Quick AI masks {#mask-ai}
LiteRAW provides four one-click mask buttons that run entirely on your device (no photos leave your machine):
- **Select subject (AI):** prioritises the main person with the on-device AI segmenter; when no person is present, uses a local focus-and-contrast algorithm and marks the result as a **Suggestion** (applied only on demand).
- **Select sky:** uses a local classic colour, texture, and edge-aware algorithm, so it works even when the person segmenter is unavailable.
- **Select background (AI):** inverts the subject mask to edit the background; inherits the **Suggestion** label when no person is detected.
- **Select all people (AI):** segments everyone in the photo into one combined mask (enabled only when the approved person segmenter is available).

1. Click the desired mask button in the **Mask** panel and wait for the status indicator to finish.
2. If the selection misses or includes areas, use **Add** (brush) or **Subtract** (hold Alt) to refine edges.
3. Adjust sliders such as Exposure and Texture; they affect only the masked area. Press `O` to show the red overlay.
**Note:** night scenes, fog, dense foliage, tangled hair, or crowded photos may need manual touch-ups at 100%.

## AI mask lifecycle and regeneration {#mask-ai-tao-lai}
- The `.literaw.json` sidecar stores only a lightweight AI mask reference; computed mask planes are cached locally.
- When you reopen a photo with an empty cache or after an algorithm/model update, the app regenerates the mask in the background while **preserving** all manual brush strokes, refinements, and slider edits, and notifies you once if the version changed.
- Cancelling a new mask job leaves no empty mask or History entry. When the person segmenter is unavailable, **Select sky** remains fully usable.

## Mask recipes {#cong-thuc-mask}
A mask combines a base component with up to 15 additional components in order from top to bottom:
- **Add (`a + b − a·b`):** combines two selections; overlapping soft strokes build up smoothly.
- **Subtract (`a · (1 − b)`):** removes unwanted areas from the mask (for example, subtracting eyes and lips from a skin mask).
- **Intersect (`a · b`):** keeps only the overlap between two components (for example, Subject ∩ Highlights to edit only the bright side of a person).

> **Brighten a face:** place a radial mask over the face, Feather 80, Exposure +0.3, Shadows +15.
> **Deepen the sky:** select the sky, Exposure −0.5, Saturation +10, Dehaze +10. Turn on the clipping warning.
> **Darken the background to make the subject stand out:** select the background, Exposure −0.4, Clarity −5.
> **Smooth skin naturally with a mask:** use an AI skin mask, Texture −15, Clarity −10; subtract the eyes and lips.
> **Soften highlights:** use a luminance mask (Lights 2–3), Highlights −30.

## Luminance zone masks {#mask-theo-do-sang}
- The photo is divided into 4 dark zones (**Darks 1–4**), 4 light zones (**Lights 1–4**), and **Midtones** for one-click selection.
- Turn on the highlight preview to see which areas are selected.
- Set **Smoothness** to 20–40 to avoid jagged edges.

## Merge brush strokes {#gop-net}
Brush strokes are stored as vectors so they stay sharp at any resolution. Painting hundreds of strokes grows the sidecar file:
- At **1.5 MiB**, the app shows a stroke budget warning; at **2 MiB**, new strokes are paused until you merge.
- Click **Merge strokes** to flatten existing brush strokes into a compact raster layer (up to 2,048 px on the long edge).
- Merging is **undoable** in a single History step, and any new strokes painted afterwards remain resolution-independent vectors.

## Common problems {#loi-thuong-gap}
- Adjustments spill into nearby areas: refine the selection, reduce Feather, or subtract areas.
- Forgot to invert: check the red overlay (`O`).
- Too many masks slow the app: combine or remove some masks.
