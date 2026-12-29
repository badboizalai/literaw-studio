// HSL Targeted Adjustment Tool (TAT) CanvasTool (SPEC-U03 REQ-U03-24, AC-U03-16).
import type { CanvasPointer, CanvasTool, CanvasToolHost } from "../../canvas/tools/CanvasToolHost";
import { commands, type ColorSample, type HslChannel } from "../../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
import { showIpcError } from "../../shell/hosts/showIpcError";
import type { ParamCommitter } from "../params/commit";

const DEFAULT_RADIUS = 2;
const DEFAULT_PX_PER_UNIT = 2;
const FALLBACK_FULL_SPAN_UNITS = 200;
const SHIFT_FACTOR = 0.1;

export interface HslTatOptions {
  sessionId: string;
  committer: Pick<ParamCommitter, "begin" | "push" | "end">;
  imageSize: () => { width: number; height: number };
  channel: () => HslChannel;
  host?: Pick<CanvasToolHost, "toCss" | "requestDraw">;
  radius?: number;
  pxPerUnit?: number;
}

interface TatDrag {
  dragId: string;
  startU: number;
  startV: number;
  curV: number;
  startCssY: number;
  useCss: boolean;
  channel: HslChannel;
  sample: ColorSample | null;
  appliedDelta: number;
  targetDelta: number;
  pumping: boolean;
  cancelled: boolean;
  samplePromise: Promise<void>;
  pumpPromise: Promise<void>;
}

const clampPixel = (u: number, len: number) =>
  len > 0 ? Math.min(Math.max(u * len, 0), Math.max(0, len - 1e-3)) : 0;

const clampDelta = (n: number) => Math.max(-200, Math.min(200, Math.round(n)));

function hasEntries(patch: unknown): boolean {
  return typeof patch === "object" && patch !== null && Object.keys(patch).length > 0;
}

export function createHslTat(options: HslTatOptions): CanvasTool {
  const radius = options.radius ?? DEFAULT_RADIUS;
  const pxPerUnit = options.pxPerUnit ?? DEFAULT_PX_PER_UNIT;
  let active: TatDrag | null = null;

  function computeDelta(drag: TatDrag, p: CanvasPointer): number {
    const raw =
      drag.useCss && options.host
        ? (drag.startCssY - options.host.toCss(p.u, p.v)[1]) / pxPerUnit
        : (drag.startV - p.v) * FALLBACK_FULL_SPAN_UNITS;
    return clampDelta(p.shift ? raw * SHIFT_FACTOR : raw);
  }

  function pump(drag: TatDrag): Promise<void> {
    if (drag.pumping || drag.cancelled || !drag.sample) return drag.pumpPromise;
    drag.pumping = true;
    const run = (async () => {
      try {
        while (!drag.cancelled && drag.sample && drag.targetDelta !== drag.appliedDelta) {
          const step = drag.targetDelta - drag.appliedDelta;
          const patch = await unwrap(
            commands.hslTatPatch(options.sessionId, drag.sample, drag.channel, step),
          );
          if (drag.cancelled) return;
          drag.appliedDelta += step;
          if (hasEntries(patch)) {
            options.committer.push("", patch, drag.dragId);
          }
        }
      } catch (e) {
        if (!drag.cancelled) {
          drag.cancelled = true;
          showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
        }
      } finally {
        drag.pumping = false;
      }
    })();
    drag.pumpPromise = run;
    return run;
  }

  async function finish(drag: TatDrag): Promise<void> {
    await drag.samplePromise;
    if (!drag.cancelled && drag.sample) {
      await pump(drag);
    }
    await options.committer.end(drag.dragId);
  }

  return {
    id: "hsl_tat",
    toolKey: "edit.hsl.tat",
    cursor: "ns-resize",
    onPointerDown(p: CanvasPointer) {
      if (active) {
        active.cancelled = true;
        void options.committer.end(active.dragId);
      }
      const { width, height } = options.imageSize();
      const x = clampPixel(p.u, width);
      const y = clampPixel(p.v, height);
      const useCss =
        !!options.host && options.host.toCss(0, 1)[1] !== options.host.toCss(0, 0)[1];
      const startCssY = useCss && options.host ? options.host.toCss(p.u, p.v)[1] : 0;

      const drag: TatDrag = {
        dragId: options.committer.begin("tat"),
        startU: p.u,
        startV: p.v,
        curV: p.v,
        startCssY,
        useCss,
        channel: options.channel(),
        sample: null,
        appliedDelta: 0,
        targetDelta: 0,
        pumping: false,
        cancelled: false,
        samplePromise: Promise.resolve(),
        pumpPromise: Promise.resolve(),
      };
      active = drag;
      options.host?.requestDraw();

      drag.samplePromise = unwrap(commands.devColorSample(options.sessionId, x, y, radius))
        .then((sample) => {
          if (drag.cancelled) return;
          drag.sample = sample;
          void pump(drag);
        })
        .catch((e) => {
          if (drag.cancelled) return;
          drag.cancelled = true;
          showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
        });
    },
    onPointerMove(p: CanvasPointer) {
      if (!active) return;
      active.curV = p.v;
      const next = computeDelta(active, p);
      if (next !== active.targetDelta) {
        active.targetDelta = next;
        void pump(active);
      }
      options.host?.requestDraw();
    },
    onPointerUp(p: CanvasPointer) {
      if (!active) return;
      const drag = active;
      active = null;
      drag.curV = p.v;
      drag.targetDelta = computeDelta(drag, p);
      options.host?.requestDraw();
      void finish(drag);
    },
    onKey() {
      return false;
    },
    draw(ctx, toCss) {
      if (!active) return;
      const [x, y0] = toCss(active.startU, active.startV);
      const [, y1] = toCss(active.startU, active.curV);
      ctx.save();
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = "rgba(255, 255, 255, 0.9)";
      ctx.beginPath();
      ctx.arc(x, y0, 5, 0, Math.PI * 2);
      ctx.moveTo(x, y0);
      ctx.lineTo(x, y1);
      ctx.stroke();
      ctx.restore();
    },
    deactivate() {
      if (!active) return;
      const drag = active;
      active = null;
      drag.cancelled = true;
      void options.committer.end(drag.dragId);
    },
  };
}
