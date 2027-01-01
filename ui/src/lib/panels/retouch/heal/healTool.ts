// Canvas tool of Heal/Clone/Remove: pointer and keyboard cursor -> spots, strokes and manual source.
import type { CanvasTool, CanvasToolHost } from "../../../canvas/tools/CanvasToolHost";
import type { HealMode } from "../../../ipc/bindings";
import type { HealController, Point } from "./heal.svelte";

/** Points of one stroke the core accepts. */
const MAX_POINTS = 4096;

export function createHealTool({ heal, mode, host, size, long, onfocushandles }: {
  heal: HealController;
  mode: HealMode;
  host: CanvasToolHost;
  /** Frame V in L0 pixels. */
  size: () => { width: number; height: number };
  /** Long edge of the source: the unit of `r`. */
  long: () => number;
  onfocushandles: () => boolean;
}): CanvasTool {
  let cursor = { u: 0.5, v: 0.5 };
  let points: [number, number, number, number][] = [];
  const radius = () => heal.brush.r * long();
  const view = (p: { u: number; v: number }): Point => [p.u * size().width, p.v * size().height];
  const asSource = (alt: boolean) => mode !== "remove" && (alt || heal.picking);

  function place(at: Point, alt: boolean) {
    if (!asSource(alt)) return void heal.spot(at);
    heal.source = at;
    heal.picking = false;
  }

  return {
    id: "heal",
    toolKey: mode === "heal" ? "retouch.heal.spot" : `retouch.heal.${mode}`,
    cursor: "crosshair",
    onPointerDown(p) {
      cursor = p;
      heal.selected = null;
      if (asSource(p.alt)) return place(view(p), true);
      points = [[...view(p), p.pressure || 1, performance.now()]];
    },
    onPointerMove(p) {
      cursor = p;
      const last = points.at(-1);
      const [x, y] = view(p);
      if (last && points.length < MAX_POINTS && Math.hypot(x - last[0], y - last[1]) >= Math.max(1, radius() / 8))
        points.push([x, y, p.pressure || 1, performance.now()]);
      host.requestDraw();
    },
    onPointerUp() {
      const [first] = points;
      if (!first) return;
      // shortcut: the stroke is sent on release; append during the drag if a live preview is wanted.
      const moved = points.some(([x, y]) => Math.hypot(x - first[0], y - first[1]) >= Math.max(2, radius() / 2));
      if (moved) void heal.stroke(points);
      else place([first[0], first[1]], false);
      points = [];
      host.requestDraw();
    },
    onKey(e) {
      if (e.ctrlKey || e.metaKey) return false;
      const { width, height } = size();
      const step = Math.max(1, radius() / 2) * (e.shiftKey ? 5 : 1);
      const move = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.code];
      if (move) {
        cursor = {
          u: Math.min(Math.max(cursor.u + (move[0] * step) / width, 0), 1),
          v: Math.min(Math.max(cursor.v + (move[1] * step) / height, 0), 1),
        };
        host.requestDraw();
        return true;
      }
      if (e.code === "Enter") {
        heal.selected = null;
        place(view(cursor), e.altKey);
        host.requestDraw();
        return true;
      }
      // The shell takes Tab for the side panels, so the way into the handles is here.
      if (e.code === "Tab" && !e.shiftKey) return onfocushandles();
      if (e.code === "Escape" && heal.picking) {
        heal.picking = false;
        return true;
      }
      return false;
    },
    draw(ctx, toCss) {
      const { width } = size();
      const [x, y] = toCss(cursor.u, cursor.v);
      const css = toCss(cursor.u + radius() / width, cursor.v)[0] - x;
      const path = new Path2D();
      path.arc(x, y, css, 0, 2 * Math.PI);
      if (points.length > 1) {
        const at = ([px, py]: number[]) => toCss(px / width, py / size().height);
        path.moveTo(...at(points[0]));
        for (const p of points) path.lineTo(...at(p));
      }
      if (heal.source) {
        const [sx, sy] = toCss(heal.source[0] / width, heal.source[1] / size().height);
        path.moveTo(sx - 8, sy);
        path.lineTo(sx + 8, sy);
        path.moveTo(sx, sy - 8);
        path.lineTo(sx, sy + 8);
      }
      // Two tones, so the outline stays visible on any photo.
      for (const [colour, w] of [["black", 3], ["white", 1]] as const) {
        ctx.strokeStyle = colour;
        ctx.lineWidth = w;
        ctx.stroke(path);
      }
    },
    deactivate() {
      points = [];
      // Esc or another tool turned this one off; a switch of mode has already moved on.
      if (heal.mode === mode) heal.mode = null;
    },
  };
}
