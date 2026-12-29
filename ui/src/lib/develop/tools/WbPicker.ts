// White-balance eyedropper CanvasTool (SPEC-U03 REQ-U03-23, AC-U03-16).
import type { CanvasPointer, CanvasTool, CanvasToolHost } from "../../canvas/tools/CanvasToolHost";
import { commands } from "../../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
import { showIpcError } from "../../shell/hosts/showIpcError";
import { toasts } from "../../shell/hosts/ToastHost.svelte";
import type { ShortcutAction } from "../../shell/registry/shortcuts";
import type { ParamCommitter } from "../params/commit";

const DEFAULT_RADIUS = 2;
const OUT_OF_RANGE_KEY = "edit.wb.picker_out_of_range.tooltip_short";

export interface WbPickerOptions {
  sessionId: string;
  committer: Pick<ParamCommitter, "apply">;
  imageSize: () => { width: number; height: number };
  host?: Pick<CanvasToolHost, "requestDraw">;
  radius?: number;
}

const clampPixel = (u: number, len: number) =>
  len > 0 ? Math.min(Math.max(u * len, 0), Math.max(0, len - 1e-3)) : 0;

export function createWbPicker(options: WbPickerOptions): CanvasTool {
  const radius = options.radius ?? DEFAULT_RADIUS;
  let hover: { u: number; v: number } | null = null;
  let gen = 0;

  async function pickAt(u: number, v: number, token: number): Promise<void> {
    const { width, height } = options.imageSize();
    const x = clampPixel(u, width);
    const y = clampPixel(v, height);
    try {
      const res = await unwrap(commands.devWbPick(options.sessionId, x, y, radius));
      if (token !== gen) return;
      await options.committer.apply(res.patch, "wb_pick");
      if (token !== gen) return;
      if (res.clamped) {
        toasts.show({ messageKey: OUT_OF_RANGE_KEY, severity: "warning" });
      }
    } catch (e) {
      if (token !== gen) return;
      if (e instanceof LiteRawError && e.ipc.code === "E_INVALID_ARG" && e.ipc.params?.path === "wb_pick") {
        toasts.show({ messageKey: OUT_OF_RANGE_KEY, severity: "warning" });
        return;
      }
      showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
    }
  }

  return {
    id: "wb_picker",
    toolKey: "edit.wb.picker",
    cursor: "crosshair",
    onPointerDown(p: CanvasPointer) {
      hover = { u: p.u, v: p.v };
      options.host?.requestDraw();
      void pickAt(p.u, p.v, ++gen);
    },
    onPointerMove(p: CanvasPointer) {
      hover = { u: p.u, v: p.v };
      options.host?.requestDraw();
    },
    onPointerUp() {},
    onKey() {
      return false;
    },
    draw(ctx, toCss) {
      if (!hover) return;
      const [x, y] = toCss(hover.u, hover.v);
      ctx.save();
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = "rgba(0, 0, 0, 0.7)";
      ctx.strokeRect(x - 6, y - 6, 12, 12);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.95)";
      ctx.strokeRect(x - 5, y - 5, 10, 10);
      ctx.restore();
    },
    deactivate() {
      gen++;
      hover = null;
    },
  };
}

/** Registers `W` in `edit` scope to toggle the WB eyedropper (SPEC-U03 §6, Q-U03-03). */
export function registerWbPickerShortcut(
  registry: { register(action: ShortcutAction): void },
  host: Pick<CanvasToolHost, "active" | "activate" | "deactivate">,
  createTool: () => CanvasTool,
): void {
  registry.register({
    actionId: "edit.wb.picker",
    keys: ["KeyW"],
    scope: "edit",
    toolKey: "edit.wb.picker",
    run() {
      if (host.active?.id === "wb_picker") host.deactivate();
      else host.activate(createTool());
    },
  });
}
