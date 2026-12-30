import type { ViewTransform } from "../../canvas/transform";
import { commands } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";
import type { ToolKey } from "../../i18n/keys.gen";
import type { ShortcutAction } from "../../shell/registry/shortcuts";

type StrokePoint = [x: number, y: number, pressure: number, timeMs: number];

export function strokePoint(
  view: Pick<ViewTransform, "imageW" | "imageH">,
  u: number,
  v: number,
  event: Pick<PointerEvent, "pointerType" | "pressure" | "timeStamp">,
): StrokePoint {
  const pressure = event.pointerType === "pen" && event.pressure > 0 ? Math.min(event.pressure, 1) : 1;
  // mask_stroke_append currently consumes full-resolution V pixels, then maps V -> S -> O.
  return [u * view.imageW, v * view.imageH, pressure, event.timeStamp];
}

interface StrokeCommands {
  append: (id: string, points: StrokePoint[]) => Promise<unknown>;
  end: (id: string) => Promise<unknown>;
  cancel: (id: string) => Promise<unknown>;
}

const ipc: StrokeCommands = {
  append: (id, points) => unwrap(commands.maskStrokeAppend(id, points)),
  end: (id) => unwrap(commands.maskStrokeEnd(id)),
  cancel: (id) => unwrap(commands.maskStrokeCancel(id)),
};

/** Queue one gesture. Keep each append ordered after begin and before end/cancel. */
export function startBrushStroke(
  started: Promise<string>,
  port = ipc,
  reportError: (error: unknown) => void = () => {},
) {
  const pending: StrokePoint[] = [];
  let count = 0;
  let frame: number | undefined;
  let inFlight: Promise<void> | undefined;
  let closed = false;
  let result: Promise<void> | undefined;

  function schedule() {
    if (closed || frame !== undefined || inFlight || pending.length === 0) return;
    frame = requestAnimationFrame(() => {
      frame = undefined;
      inFlight = started.then(async (id) => {
        if (!closed) await port.append(id, pending.splice(0, 256));
      }).catch((error: unknown) => {
        void close(false).catch(() => {});
        reportError(error);
        throw error;
      });
      void inFlight.then(() => {
        inFlight = undefined;
        schedule();
      }, () => {});
    });
  }

  function close(commit: boolean): Promise<void> {
    if (result) return result;
    closed = true;
    if (frame !== undefined) cancelAnimationFrame(frame);
    result = (async () => {
      const id = await started;
      try {
        await inFlight;
        if (commit && count > 0) {
          while (pending.length > 0) await port.append(id, pending.splice(0, 256));
          await port.end(id);
        } else {
          await port.cancel(id);
        }
      } catch (error) {
        await port.cancel(id).catch(() => {});
        throw error;
      }
    })();
    return result;
  }

  // Observe begin failure even if the user has already left the canvas.
  void started.catch((error: unknown) => {
    if (!closed) {
      void close(false).catch(() => {});
      reportError(error);
    }
  });

  return {
    add(point: StrokePoint) {
      if (closed || count >= 4096) return;
      count++;
      pending.push(point);
      schedule();
    },
    finish: () => close(true),
    cancel: () => close(false),
  };
}

export interface MaskBrushSettings {
  r: number;
  feather: number;
  flow: number;
  density: number;
  pressure: "none" | "size" | "flow" | "size_flow";
}

export function beginBrushStroke(
  sessionId: string,
  maskId: string,
  cid: string | null,
  settings: MaskBrushSettings,
  alt: boolean,
  reportError: (error: unknown) => void,
) {
  const started = unwrap(commands.maskStrokeBegin(sessionId, maskId, cid, { ...settings, erase: alt }))
    .then(({ strokeId }) => strokeId);
  return startBrushStroke(started, ipc, reportError);
}

/** `[`/`]` resize (10 % steps, schema range), Shift+`[`/`]` feather. */
export function brushShortcuts(
  enabledWhen: () => boolean,
  get: () => MaskBrushSettings,
  set: (next: MaskBrushSettings) => void,
): ShortcutAction[] {
  const size = (factor: number) => set({ ...get(), r: Math.min(0.25, Math.max(0.001, get().r * factor)) });
  const feather = (step: number) =>
    set({ ...get(), feather: Math.min(1, Math.max(0, Math.round((get().feather + step) * 10) / 10)) });
  const action = (name: string, combo: string, toolKey: ToolKey, run: () => void): ShortcutAction =>
    ({ actionId: `edit.mask_brush_${name}`, keys: [combo], scope: "edit", toolKey, enabledWhen, run });
  return [
    action("smaller", "BracketLeft", "edit.mask.brush", () => size(1 / 1.1)),
    action("bigger", "BracketRight", "edit.mask.brush", () => size(1.1)),
    action("harder", "Shift+BracketLeft", "edit.mask.feather", () => feather(-0.1)),
    action("softer", "Shift+BracketRight", "edit.mask.feather", () => feather(0.1)),
  ];
}
