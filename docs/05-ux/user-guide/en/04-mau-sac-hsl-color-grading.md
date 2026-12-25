---
title: Colour
locale_status: draft
order: 4
keywords: [hsl, tone curve, color grading, tone, skin tone, point color, targeted adjustment, preview tone zones]
---
# Colour: Tone Curve, HSL, and Color Grading

## Tone curve {#duong-cong}
1. Open the **Tone curve** panel. The diagonal line is the original photo.
2. Click the line to add a point; drag up to brighten or down to darken. Double-click a point to remove it.
3. **Gentle S-curve**: raise the highlights region by 3–5 and lower shadows by 3–5 for crisp contrast.
4. **Lift blacks (fade)**: raise the bottom-left corner by 10–25 for a film fade look.
5. Edit individual Red, Green, and Blue channels to tint shadows or highlights (for example, lift the Blue channel in shadows for a Korean look).
6. **Parametric sliders**: Highlights, Lights, Darks, and Shadows tune each tonal region with sliders; **Region splits** move the boundaries between the 4 regions.
7. **Monotone lock** (enabled by default): prevents a point from crossing its neighbours so tones never invert. Disable it only when an inverted curve is intentional. **Reset channel** clears all points on the active channel.
> **Recipe – Matte film look:** lift blacks +15; lower whites slightly to 250; Blue channel shadows +5.

## HSL & Point Color {#hsl}
HSL adjusts **Hue**, **Saturation**, and **Luminance** independently across 8 colour bands (Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta). Use **Targeted adjustment** (TAT) to pick a channel and drag vertically directly on a colour in the photo — the app distributes the adjustment across at most two adjacent bands (neutral greys remain unchanged).
**Tuning skin tones (essential for Asian skin):** skin lives primarily in **Orange** (with adjacent Red and Yellow).
- Dull or dark skin: Orange – Luminance +10 to +25.
- Yellowish skin: Yellow – Saturation −10 to −30; Orange – Hue −3.
- Flushed or reddish skin: Red – Saturation −5 to −15.
- Over-saturated orange skin: Orange – Saturation −5 to −20.
To adjust a single specific colour (clothing, lips): use **Point Color** and keep Range narrow.
Enable **Skin protect** when applying strong presets.
> **Recipe – Creamy skin:** Orange: Hue 0, Saturation −15, Luminance +15; Yellow: Saturation −20.

## Color grading {#color-grading}
Add colour tints to Shadows, Midtones, Highlights, and Global using the colour wheels. Toggle **Preview tone zones** while dragging **Blending** or **Balance** to inspect the boundaries between the three luminance zones.
1. **Highlights**: Hue 40–60 (cream yellow), Saturation 8–15 for a warm creamy tone.
2. **Shadows**: Hue 200–220 (teal) at 5–15 for a cinematic look; Hue 30 at Sat 10 for warmth.
3. **Blending** 50–70 for smooth transitions; **Balance** shifts influence toward highlights (+) or shadows (−).
4. Midtones strongly affect skin: keep Sat ≤ 10.
5. **Keyboard control**: when a wheel is focused, press `←`/`→` to change Hue by 1° and `↑`/`↓` to change Saturation by 1 (hold `Shift` for ×10 steps), or enter numeric values directly; click **Reset wheel** (or double-click the centre) to zero it.
> **Recipe – Cream tone:** Shadows Hue 30 / Sat 10, Highlights Hue 50 / Sat 12, Balance 0.
> **Recipe – Korean tone (starting point):** Temperature −3, Tint +6, Exposure +0.4, Contrast −25, Shadows +35, lift Blue in highlights.

## Common pitfalls {#loi-thuong-gap}
- Green or purple cast on skin: check Midtones colour grading and LUTs; enable Skin protect.
- Flat, muddy colours: lower Saturation and use Vibrance instead.
