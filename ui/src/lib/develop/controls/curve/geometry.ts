// Points of the curve editor in [0,1]² (REQ-U03-18, -19). The curve between them comes from `curve_sample`.

export type Point = [number, number];

export const MAX_POINTS = 16;
/** One displayed level; also the smallest distance in x between two points. */
export const UNIT = 1 / 255;
/** How far (in graph widths) a point must leave the frame to be removed: y = 0 and y = 1 are easy to overshoot. */
const OUT = 0.08;
/** `/curve/parametric/splits` as the core validates it (literaw-core `params/validate.rs`). */
export const SPLIT_RANGES = [
  [0.05, 0.45],
  [0.3, 0.7],
  [0.55, 0.95],
] as const;
export const SPLIT_STEP = 0.01;
/** What the empty array of the params means. */
export const IDENTITY: Point[] = [
  [0, 0],
  [1, 1],
];

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Equal up to float noise, far below one level. */
export const samePoints = (a: Point[], b: Point[]) =>
  a.length === b.length && a.every((p, i) => Math.abs(p[0] - b[i][0]) < 1e-6 && Math.abs(p[1] - b[i][1]) < 1e-6);

export const isEnd = (points: Point[], i: number) => i <= 0 || i >= points.length - 1;

export const isOutside = ([x, y]: Point) => Math.min(x, y) < -OUT || Math.max(x, y) > 1 + OUT;

/** The core needs strictly increasing x, so only y depends on `lock`. */
export function movePoint(points: Point[], i: number, [x, y]: Point, lock: boolean): Point[] {
  const prev = points[i - 1];
  const next = points[i + 1];
  const lo = prev ? prev[0] + UNIT : 0;
  const hi = next ? next[0] - UNIT : 1;
  // A curve drawn with the lock off may have its neighbours the other way round.
  const [y0, y1] = lock ? [prev?.[1] ?? 0, next?.[1] ?? 1].sort((a, b) => a - b) : [0, 1];
  const moved: Point = [lo <= hi ? clamp(x, lo, hi) : points[i][0], clamp(y, y0, y1)];
  return points.map((p, k) => (k === i ? moved : p));
}

/** Null when there are 16 points already or a neighbour is less than one level away. */
export function addPoint(points: Point[], at: Point, lock: boolean): { points: Point[]; index: number } | null {
  const x = clamp(at[0], 0, 1);
  if (points.length >= MAX_POINTS || points.some((p) => Math.abs(p[0] - x) < UNIT)) return null;
  const index = points.filter((p) => p[0] < x).length;
  const added: Point[] = [...points.slice(0, index), [x, at[1]], ...points.slice(index)];
  return { points: movePoint(added, index, [x, at[1]], lock), index };
}

/** Halfway to the next point; from the last one, halfway to the one before. */
export function halfway(points: Point[], i: number): Point {
  const a = points[i];
  const b = points[i + 1] ?? points[i - 1];
  return [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
}

/** The same array for an end point. */
export const removePoint = (points: Point[], i: number): Point[] =>
  isEnd(points, i) ? points : points.filter((_, k) => k !== i);

export function moveSplit(splits: number[], i: number, x: number): number[] {
  const lo = Math.max(SPLIT_RANGES[i][0], (splits[i - 1] ?? 0) + SPLIT_STEP);
  const hi = Math.min(SPLIT_RANGES[i][1], (splits[i + 1] ?? 1) - SPLIT_STEP);
  const moved = Number(clamp(x, lo, hi).toFixed(2));
  return splits.map((s, k) => (k === i ? moved : s));
}

// SVG paths in the 256 × 256 box of the graph, y down.
const SIZE = 256;

/** `samples[i]` = C(i/256). */
export const linePath = (samples: readonly (number | null)[]) =>
  samples.map((v, i) => `${i ? "L" : "M"}${i} ${(SIZE - (v ?? 0) * SIZE).toFixed(2)}`).join("");

/** The end bins are left out of the scale, as in the Histogram panel. */
export function histogramPath(bins: Uint32Array): string {
  const max = bins.subarray(1, 255).reduce((a, n) => Math.max(a, n), 1);
  const top = [...bins].map((n, i) => `L${i + 0.5} ${SIZE - Math.min(1, n / max) * SIZE}`);
  return `M0 ${SIZE}${top.join("")}L${SIZE} ${SIZE}Z`;
}
