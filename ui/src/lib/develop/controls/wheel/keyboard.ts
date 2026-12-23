// Keys of the colour wheel (REQ-U03-22): ←/→ hue, ↑/↓ saturation, Alt+↑/↓ luminance, Shift ×10.

export type Wheel = { h: number; s: number; l: number };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** The axis that changes, or null for a key the wheel does not use. */
export function keyStep(v: Wheel, key: string, shift: boolean, alt: boolean): Partial<Wheel> | null {
  const sign = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[key];
  if (!sign) return null;
  const step = sign * (shift ? 10 : 1);
  if (key === "ArrowLeft" || key === "ArrowRight") return alt ? null : { h: (v.h + step + 360) % 360 };
  return alt ? { l: clamp(v.l + step, -100, 100) } : { s: clamp(v.s + step, 0, 100) };
}
