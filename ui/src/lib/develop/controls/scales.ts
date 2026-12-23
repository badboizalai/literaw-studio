// Slider position ↔ value (SPEC-U03 contracts/control-mapping.md §2).
import type { ControlDescriptor } from "./ControlFactory";

export interface SliderScale {
  toPos(value: number): number;
  fromPos(pos: number): number;
}

// Mired knee of SPEC-P05 plan §2.5: the first 80 % of travel ends at 12000 K.
const KNEE_POS = 0.8;
const KNEE_MIRED = 1e6 / 12000;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Decimal places shown for `step` (control-mapping.md §7). */
export const decimals = (step: number) => Math.max(0, -Math.floor(Math.log10(step)));

/** Nearest grid value `min + k·step`, clamped to the range. */
export function snap(value: number, d: ControlDescriptor): number {
  const { min = 0, max = 1, step = 0.01 } = d;
  const v = Math.round((value - min) / step) * step + min;
  // Drop float noise such as 0.35000000000000003.
  return clamp(Number(v.toFixed(10)), min, max);
}

export function makeScale(d: ControlDescriptor): SliderScale {
  const { min = 0, max = 1 } = d;
  if (d.scale !== "mired") {
    return {
      toPos: (value) => clamp((value - min) / (max - min), 0, 1),
      fromPos: (pos) => snap(min + clamp(pos, 0, 1) * (max - min), d),
    };
  }
  const lo = 1e6 / min;
  const hi = 1e6 / max;
  return {
    toPos(value) {
      const mired = 1e6 / clamp(value, min, max);
      return mired >= KNEE_MIRED
        ? (KNEE_POS * (lo - mired)) / (lo - KNEE_MIRED)
        : KNEE_POS + ((1 - KNEE_POS) * (KNEE_MIRED - mired)) / (KNEE_MIRED - hi);
    },
    fromPos(pos) {
      const p = clamp(pos, 0, 1);
      const mired =
        p <= KNEE_POS
          ? lo + (p / KNEE_POS) * (KNEE_MIRED - lo)
          : KNEE_MIRED + ((p - KNEE_POS) / (1 - KNEE_POS)) * (hi - KNEE_MIRED);
      return snap(1e6 / mired, d);
    },
  };
}
