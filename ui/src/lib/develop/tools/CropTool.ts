// Crop and Straighten CanvasTools (SPEC-U03 REQ-U03-27, AC-U03-18). Both draw on frame P (REQ-P10-11).
import type { CanvasPointer, CanvasTool, CanvasToolHost } from "../../canvas/tools/CanvasToolHost";
import { commands } from "../../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
import { showIpcError } from "../../shell/hosts/showIpcError";
import type { ParamCommitter } from "../params/commit";

/** `geometry.crop`: 0..1 of frame P, before the rotation by `angle` around its centre. */
export interface CropRect {
  x: number;
  y: number;
  w: number;
  h: number;
}
/** Frame P in L0 pixels. */
export interface FrameSize {
  width: number;
  height: number;
}
export type CropOption = "grid" | "constrain";
/** What the canvas offers to the Crop panel. */
export interface CropControls {
  readonly active: "crop" | "straighten" | null;
  readonly frame: FrameSize | undefined;
  readonly options: Readonly<Record<CropOption, boolean>>;
  setOption(option: CropOption, on: boolean): void;
  toggle(id: "crop" | "straighten"): void;
}
export interface CropLimits {
  frame: FrameSize;
  /** Degrees. */
  angle: number;
  /** Width / height in pixels; null = free. */
  ratio: number | null;
  /** Keep the rotated crop inside frame P. */
  constrain: boolean;
}
type Committer = Pick<ParamCommitter, "begin" | "push" | "end">;
type Handle = readonly [number, number];
/** Crop in frame P pixels. */
interface Box {
  cx: number;
  cy: number;
  w: number;
  h: number;
}

const MIN_SIDE_PX = 16;
const HANDLE_REACH_CSS = 12;
const MIN_LINE_CSS = 10;
const SIDES = [-1, 0, 1];
const HANDLES: Handle[] = SIDES.flatMap((hx) => SIDES.map((hy) => [hx, hy] as const)).filter(([x, y]) => x || y);

/** `null` for `free` and `custom`. */
export function lockedRatio(aspect: unknown, frame: FrameSize): number | null {
  if (aspect === "original") return frame.width / frame.height;
  const [a, b] = String(aspect).split(":").map(Number);
  return a > 0 && b > 0 ? a / b : null;
}

function rotate(x: number, y: number, degrees: number): [number, number] {
  const r = (degrees * Math.PI) / 180;
  return [x * Math.cos(r) - y * Math.sin(r), x * Math.sin(r) + y * Math.cos(r)];
}

const toBox = (c: CropRect, f: FrameSize): Box => ({
  cx: (c.x + c.w / 2) * f.width,
  cy: (c.y + c.h / 2) * f.height,
  w: c.w * f.width,
  h: c.h * f.height,
});

function toCrop(b: Box, f: FrameSize): CropRect {
  const w = Math.min(b.w / f.width, 1);
  const h = Math.min(b.h / f.height, 1);
  // The core refuses x + w > 1, also when only the last bit is over.
  const place = (centre: number, size: number) => Math.max(0, Math.min(centre - size / 2, 1 - size));
  return { x: place(b.cx / f.width, w), y: place(b.cy / f.height, h), w, h };
}

const lerp = (a: Box, b: Box, t: number): Box => ({
  cx: a.cx + (b.cx - a.cx) * t,
  cy: a.cy + (b.cy - a.cy) * t,
  w: a.w + (b.w - a.w) * t,
  h: a.h + (b.h - a.h) * t,
});

/** Distances to the borders of frame P; negative = outside. All are linear in the box. */
function margins(b: Box, { frame, angle, constrain }: CropLimits): number[] {
  const inside = (x: number, y: number) => [x, y, frame.width - x, frame.height - y];
  const corner = (sx: number, sy: number, degrees: number) => {
    const [x, y] = rotate((sx * b.w) / 2, (sy * b.h) / 2, degrees);
    return inside(b.cx + x, b.cy + y);
  };
  const upright = [corner(-1, -1, 0), corner(1, 1, 0)];
  if (!constrain || angle === 0) return upright.flat();
  return [...upright, corner(-1, -1, angle), corner(1, -1, angle), corner(1, 1, angle), corner(-1, 1, angle)].flat();
}

/** How far (0..1) `from` can go towards `to` before it leaves the frame. */
function reach(from: Box, to: Box, limits: CropLimits): number {
  const before = margins(from, limits);
  return margins(to, limits).reduce((t, after, i) => {
    if (after >= 0 || after >= before[i]) return t;
    const room = Math.max(before[i], 0);
    return Math.min(t, room / (room - after));
  }, 1);
}

/** `start` as a box of the locked ratio, never larger than it was. */
function startBox(start: CropRect, { frame, ratio }: CropLimits): Box {
  const box = toBox(start, frame);
  return ratio ? { ...box, w: Math.min(box.w, box.h * ratio), h: Math.min(box.h, box.w / ratio) } : box;
}

/** Moves (`handle` = [0, 0]) or resizes the crop by a pointer move of (`dx`, `dy`) pixels of frame P. */
export function dragCrop(start: CropRect, [hx, hy]: Handle, dx: number, dy: number, limits: CropLimits): CropRect {
  const { frame, angle, ratio } = limits;
  const box = startBox(start, limits);
  const moving = !hx && !hy;
  const minW = Math.min(MIN_SIDE_PX, box.w);
  const minH = Math.min(MIN_SIDE_PX, box.h);
  const [px, py] = moving ? [dx, dy] : rotate(dx, dy, -angle);

  function after(x: number, y: number): Box {
    if (moving) return { ...box, cx: box.cx + x, cy: box.cy + y };
    let w = Math.max(box.w + hx * x, minW);
    let h = Math.max(box.h + hy * y, minH);
    if (ratio) {
      w = !hx ? h * ratio : !hy ? w : Math.max(w, h * ratio);
      h = w / ratio;
    }
    // The opposite side or corner stays where it is.
    const [sx, sy] = rotate((hx * (w - box.w)) / 2, (hy * (h - box.h)) / 2, angle);
    return { cx: box.cx + sx, cy: box.cy + sy, w, h };
  }

  if (ratio && !moving) {
    const to = after(px, py);
    return toCrop(lerp(box, to, reach(box, to, limits)), frame);
  }
  // One axis after the other, so the crop slides along a border instead of sticking to it.
  const x = px * reach(box, after(px, 0), limits);
  const mid = after(x, 0);
  const to = after(x, py);
  return toCrop(lerp(mid, to, reach(mid, to, limits)), frame);
}

/** Keyboard equivalent of a drag: sets one number, as far as the frame allows. */
export function setCropField(start: CropRect, field: keyof CropRect, value: number, limits: CropLimits): CropRect {
  const { frame, ratio } = limits;
  const box = startBox(start, limits);
  const target = { ...toCrop(box, frame), [field]: value };
  if (ratio && field === "w") target.h = (value * frame.width) / ratio / frame.height;
  if (ratio && field === "h") target.w = (value * frame.height * ratio) / frame.width;
  const to = toBox(target, frame);
  return toCrop(lerp(box, to, reach(box, to, limits)), frame);
}

type Point = Pick<CanvasPointer, "u" | "v">;

/** `crop.angle` that makes the line level or plumb, whichever is nearer (REQ-P10-18). */
export function straightenAngle(p1: Point, p2: Point, frame: FrameSize): number {
  const degrees = (Math.atan2((p2.v - p1.v) * frame.height, (p2.u - p1.u) * frame.width) * 180) / Math.PI;
  const angle = ((((degrees + 45) % 90) + 90) % 90) - 45;
  return Math.round(angle * 100) / 100 + 0; // the step of the parameter; never -0
}

/**
 * For the angle and the perspective: each edit is followed by the crop that fits it, under the same
 * `coalesceKey`, so both are one undo step (REQ-P10-13). The core fits the params it holds, so the edit goes first.
 */
export function fitCommitter(sessionId: string, committer: Committer, constrain: () => boolean): Committer {
  let id = "";
  let stale = false;
  let running = false;

  async function fit() {
    stale = true;
    if (running) return;
    running = true;
    try {
      while (stale) {
        stale = false;
        const key = id;
        await committer.end(key);
        const { x, y, w, h } = await unwrap(commands.geomFitCrop(sessionId, null));
        if (key !== id) continue;
        committer.push("/geometry/crop", { x, y, w, h }, key);
        await committer.end(key);
      }
    } catch (e) {
      showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
    } finally {
      running = false;
    }
  }

  return {
    begin: (path) => committer.begin(path),
    end: (dragId) => committer.end(dragId),
    push(path, value, dragId) {
      if (!constrain()) return committer.push(path, value, dragId);
      id = dragId ?? committer.begin(path);
      committer.push(path, value, id);
      void fit();
    },
  };
}

export interface CropToolOptions {
  sessionId: string;
  committer: Committer;
  host: Pick<CanvasToolHost, "toCss" | "requestDraw">;
  frame: () => FrameSize;
  crop: () => CropRect;
  angle: () => number;
  aspect: () => unknown;
  constrain: () => boolean;
  grid: () => boolean;
  /** The crop while it is dragged; null = the stored one again. */
  onpreview: (crop: CropRect | null) => void;
}

export function createCropTool(options: CropToolOptions): CanvasTool {
  const { host, committer } = options;
  let drag: { handle: Handle; from: CanvasPointer; start: CropRect } | null = null;
  let live: CropRect | null = null;

  /** Handle position (-1..1 from the centre) in 0..1 of frame P. */
  function point(crop: CropRect, hx: number, hy: number): [number, number] {
    const frame = options.frame();
    const box = toBox(crop, frame);
    const [x, y] = rotate((hx * box.w) / 2, (hy * box.h) / 2, options.angle());
    return [(box.cx + x) / frame.width, (box.cy + y) / frame.height];
  }

  function handleAt(p: CanvasPointer): Handle | null {
    const [x, y] = host.toCss(p.u, p.v);
    const crop = options.crop();
    const [distance, nearest] = HANDLES.map((handle) => {
      const [hx, hy] = host.toCss(...point(crop, ...handle));
      return [Math.hypot(x - hx, y - hy), handle] as const;
    }).reduce((a, b) => (b[0] < a[0] ? b : a));
    if (distance <= HANDLE_REACH_CSS) return nearest;
    const frame = options.frame();
    const box = toBox(crop, frame);
    const [lx, ly] = rotate(p.u * frame.width - box.cx, p.v * frame.height - box.cy, -options.angle());
    return Math.abs(lx) <= box.w / 2 && Math.abs(ly) <= box.h / 2 ? [0, 0] : null;
  }

  function moveTo(p: CanvasPointer) {
    if (!drag) return;
    const { handle, from, start } = drag;
    const frame = options.frame();
    live = dragCrop(start, handle, (p.u - from.u) * frame.width, (p.v - from.v) * frame.height, {
      frame,
      angle: options.angle(),
      ratio: lockedRatio(options.aspect(), frame),
      constrain: options.constrain(),
    });
    options.onpreview(live);
    host.requestDraw();
  }

  function stop() {
    drag = null;
    live = null;
    options.onpreview(null);
    host.requestDraw();
  }

  return {
    id: "crop",
    toolKey: "edit.crop.tool",
    cursor: "move",
    wantsUncropped: true,
    onPointerDown(p) {
      const handle = handleAt(p);
      drag = handle && { handle, from: p, start: options.crop() };
    },
    onPointerMove: moveTo,
    onPointerUp(p) {
      if (!drag) return;
      if (p.u !== drag.from.u || p.v !== drag.from.v) {
        moveTo(p);
        const id = committer.begin("/geometry/crop");
        committer.push("/geometry/crop", live, id);
        void committer.end(id);
      }
      stop();
    },
    onKey: () => false,
    draw(ctx, toCss) {
      const crop = live ?? options.crop();
      const at = (hx: number, hy: number) => toCss(...point(crop, hx, hy));
      const line = (...points: Handle[]) => {
        ctx.beginPath();
        points.forEach(([hx, hy], i) => (i ? ctx.lineTo(...at(hx, hy)) : ctx.moveTo(...at(hx, hy))));
      };
      ctx.save();
      ctx.lineWidth = 1;
      if (options.grid()) {
        ctx.strokeStyle = "rgba(255, 255, 255, 0.5)";
        for (const third of [-1 / 3, 1 / 3]) {
          line([third, -1], [third, 1]);
          ctx.stroke();
          line([-1, third], [1, third]);
          ctx.stroke();
        }
      }
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = "rgba(255, 255, 255, 0.95)";
      line([-1, -1], [1, -1], [1, 1], [-1, 1]);
      ctx.closePath();
      ctx.stroke();
      ctx.fillStyle = "rgba(255, 255, 255, 0.95)";
      ctx.strokeStyle = "rgba(0, 0, 0, 0.7)";
      for (const handle of HANDLES) {
        const [x, y] = at(...handle);
        ctx.fillRect(x - 4, y - 4, 8, 8);
        ctx.strokeRect(x - 4, y - 4, 8, 8);
      }
      ctx.restore();
    },
    deactivate: stop,
  };
}

export function createStraightenTool(options: CropToolOptions): CanvasTool {
  const { host } = options;
  const committer = fitCommitter(options.sessionId, options.committer, options.constrain);
  let line: { from: CanvasPointer; to: CanvasPointer } | null = null;

  return {
    id: "straighten",
    toolKey: "edit.crop.straighten_tool",
    cursor: "crosshair",
    wantsUncropped: true,
    onPointerDown(p) {
      line = { from: p, to: p };
    },
    onPointerMove(p) {
      if (!line) return;
      line.to = p;
      host.requestDraw();
    },
    onPointerUp(p) {
      if (!line) return;
      const { from } = line;
      line = null;
      host.requestDraw();
      const [x0, y0] = host.toCss(from.u, from.v);
      const [x1, y1] = host.toCss(p.u, p.v);
      if (Math.hypot(x1 - x0, y1 - y0) < MIN_LINE_CSS) return;
      const id = committer.begin("/geometry/crop/angle");
      committer.push("/geometry/crop/angle", straightenAngle(from, p, options.frame()), id);
      void committer.end(id);
    },
    onKey: () => false,
    draw(ctx, toCss) {
      if (!line) return;
      const [x0, y0] = toCss(line.from.u, line.from.v);
      const [x1, y1] = toCss(line.to.u, line.to.v);
      ctx.save();
      for (const [width, style] of [[3, "rgba(0, 0, 0, 0.7)"], [1.5, "rgba(255, 255, 255, 0.95)"]] as const) {
        ctx.lineWidth = width;
        ctx.strokeStyle = style;
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.lineTo(x1, y1);
        ctx.stroke();
      }
      ctx.restore();
    },
    deactivate() {
      line = null;
    },
  };
}
