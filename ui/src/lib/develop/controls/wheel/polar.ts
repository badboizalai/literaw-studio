// Wheel position ↔ {h,s} (control-mapping.md §5): 0° at 3 o'clock, counter-clockwise, radius = s/100.
// x, y are screen offsets from the centre in radii (y grows downwards).

export function toPolar(x: number, y: number): { h: number; s: number } {
  const degrees = (Math.atan2(-y, x) * 180) / Math.PI;
  return { h: (Math.round(degrees) + 360) % 360, s: Math.round(Math.min(1, Math.hypot(x, y)) * 100) };
}

export function fromPolar(h: number, s: number): { x: number; y: number } {
  const rad = (h * Math.PI) / 180;
  return { x: (Math.cos(rad) * s) / 100, y: (-Math.sin(rad) * s) / 100 };
}
