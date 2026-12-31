// Browser IPC stand-in shared by the Develop scenarios and benchmarks.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page } from "@playwright/test";
import type { ParamMeta } from "../../../ui/src/lib/ipc/bindings";

export const catalog: ParamMeta[] = JSON.parse(readFileSync(resolve(__dirname, "../../../ui/tests/fixtures/param_catalog.raw.json"), "utf8"));

interface DevE2EState {
  setCalls: Array<{ patch: Record<string, unknown>; coalesceKey?: string; label?: string }>;
  resetCalls: Array<{ scope: string }>;
  undoCount: number;
  wbPicks: Array<[number, number]>;
  tatSteps: number[];
  autoCalls: number;
  luts: Array<{ id: string; name: string }>;
  params: Record<string, unknown>;
}
declare global {
  interface Window {
    devE2E: DevE2EState;
    devBenchmarkUndo(params: Record<string, unknown>): void;
  }
}

export async function prepareDevelopSession(
  page: Page,
  initialParams: Record<string, unknown> = {},
  level: "oneclick" | "basic" | "advanced" = "advanced",
) {
  await page.route(/\/(thumb|preview)\//, (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect width="64" height="48" fill="gray"/></svg>',
    }),
  );
  await page.addInitScript(
    ({ catalog, initialParams, level }) => {
      const callbacks = new Map<number, (value: unknown) => void>();
      const listeners = new Map<number, { event: string; handler: number }>();
      const emit = (name: string, payload: unknown) => {
        for (const [id, entry] of listeners) {
          if (entry.event === name) callbacks.get(entry.handler)?.({ id, payload });
        }
      };
      const settings = {
        locale: "vi",
        theme: "dark",
        ui: { font_scale: 1, canvas_bg: "dark", level },
        tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
      };
      const mergePatch = (target: Record<string, unknown>, patch: Record<string, unknown>) => {
        for (const [k, v] of Object.entries(patch)) {
          if (v === null) delete target[k];
          else if (typeof v === "object" && !Array.isArray(v) && typeof target[k] === "object" && target[k] !== null) {
            mergePatch(target[k] as Record<string, unknown>, v as Record<string, unknown>);
          } else {
            target[k] = structuredClone(v);
          }
        }
      };
      let next = 0;
      let version = 1;
      const history: Record<string, unknown>[] = [];
      const state: DevE2EState = {
        setCalls: [],
        resetCalls: [],
        undoCount: 0,
        wbPicks: [],
        tatSteps: [],
        autoCalls: 0,
        luts: [],
        params: structuredClone(initialParams),
      };
      window.devE2E = state;
      window.devBenchmarkUndo = (params) => {
        state.params = params;
        emit("dev://params-changed", { sessionId: "img1", version: ++version, source: "undo" });
      };

      const sendFrame = (sessionId: string, handler: number) => {
        const w = 16;
        const h = 12;
        const buffer = new ArrayBuffer(32 + w * h * 4);
        const header = new DataView(buffer);
        [0x4c525046, w, h, w * 4].forEach((v, i) => header.setUint32(i * 4, v, true));
        header.setUint16(16, 1, true);
        header.setUint16(18, 1, true);
        header.setUint32(20, version, true);
        header.setBigUint64(24, BigInt(version), true);
        emit("dev://preview-frame", { sessionId, gen: version, w, h, version, level: 2, final: true, variant: "after" });
        callbacks.get(handler)?.({ index: 0, message: buffer });
      };

      let sessionHandler = 0;
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          transformCallback: (cb: (v: unknown) => void) => {
            callbacks.set(++next, cb);
            return next;
          },
          unregisterCallback: (id: number) => callbacks.delete(id),
          convertFileSrc: (path: string) => "/" + path,
          invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
            switch (cmd) {
              case "settings_get":
                return structuredClone(settings);
              case "settings_set": {
                const { ui, ...rest } = (args.patch as { ui?: object }) ?? {};
                Object.assign(settings, rest);
                if (ui) Object.assign(settings.ui, ui);
                return structuredClone(settings);
              }
              case "onboarding_get_state":
                return { setupVersion: 1 };
              case "batch_auto_sync_get":
                return { enabled: false, primary: null, targets: 0, groups: [] };
              case "app_get_state":
                return { openSessions: [], runningJobs: [], safeMode: false };
              case "lib_pick_folder":
                return { folderId: "f1", path: "/photos" };
              case "lib_list_images":
                return {
                  items: [{ imageId: "img1", filename: "test.DNG", kind: "raw", w: 640, h: 480, rating: 0 }],
                  total: 1,
                };
              case "dev_open_image": {
                const ch = args.channel as string | { toJSON(): string };
                const serialized = typeof ch === "string" ? ch : ch.toJSON();
                sessionHandler = Number(serialized.split("__CHANNEL__:")[1]);
                setTimeout(() => sendFrame("img1", sessionHandler), 10);
                return {
                  sessionId: "img1",
                  params: structuredClone(state.params),
                  paramsVersion: version,
                  sourceKind: "raw",
                  readonly: false,
                  meta: { width: 640, height: 480 },
                  previewInit: { embeddedJpegUrl: "literaw://preview/img1/256" },
                };
              }
              case "dev_param_catalog":
                return structuredClone(catalog);
              case "dev_get_params":
                return { params: structuredClone(state.params), paramsVersion: version, sourceKind: "raw" };
              case "dev_set_params": {
                history.push(structuredClone(state.params));
                const patch = (args.patch as Record<string, unknown>) ?? {};
                mergePatch(state.params, patch);
                state.setCalls.push({
                  patch: structuredClone(patch),
                  coalesceKey: args.coalesceKey as string | undefined,
                  label: args.label as string | undefined,
                });
                version += 1;
                return { paramsVersion: version };
              }
              case "dev_reset_params": {
                history.push(structuredClone(state.params));
                state.resetCalls.push({ scope: String(args.scope ?? "all") });
                state.params = {};
                version += 1;
                emit("dev://params-changed", { sessionId: "img1", version, source: "reset" });
                return { paramsVersion: version };
              }
              case "dev_undo": {
                const prev = history.pop();
                if (prev) {
                  state.params = prev;
                  state.undoCount += 1;
                  version += 1;
                  emit("dev://params-changed", { sessionId: "img1", version, source: "undo" });
                }
                return { paramsVersion: version };
              }
              case "dev_auto_tone": {
                state.autoCalls += 1;
                return { exposure: { ev: 0.65 }, tone: { highlights: -15, shadows: 20 } };
              }
              case "dev_wb_info":
                return { asShot: { tempK: 5500, tint: 0 }, asShotValid: true, auto: null };
              case "dev_wb_pick": {
                const x = Number(args.x);
                const y = Number(args.y);
                state.wbPicks.push([x, y]);
                if (x < 40) {
                  throw {
                    code: "E_INVALID_ARG",
                    messageKey: "edit.wb.picker_out_of_range",
                    params: { path: "wb_pick" },
                    severity: "warning",
                    recoverable: true,
                  };
                }
                return { patch: { wb: { mode: "picker", temp_k: 5200, tint: 3 } }, clamped: false, validFraction: 1 };
              }
              case "dev_color_sample":
                return { oklch: [0.5, 0.1, 120], bandWeights: [0, 0, 0, 1, 0, 0, 0, 0], zoneWeights: [0, 1, 0], sourceXy: [args.x, args.y] };
              case "hsl_tat_patch": {
                const delta = Number(args.delta ?? 0);
                state.tatSteps.push(delta);
                return { hsl: { green: { s: delta } } };
              }
              case "curve_sample": {
                const samples = Array.from({ length: 257 }, (_, i) => i / 256);
                return { rgb: samples, r: samples, g: samples, b: samples };
              }
              case "geom_fit_crop":
                return { x: 0.05, y: 0.05, w: 0.9, h: 0.9 };
              case "geom_rotate":
                return { rotate: 90, flip_h: false, crop: { x: 0, y: 0, w: 1, h: 1 } };
              case "dev_list_profiles":
                return [];
              case "look_list":
                return structuredClone(state.luts);
              case "look_import_lut_bytes": {
                const name = String(args.name ?? "");
                if (name.includes("broken")) {
                  throw {
                    code: "E_INVALID_ARG",
                    messageKey: "common.error.lut_invalid",
                    params: { path: "lut" },
                    severity: "error",
                    recoverable: true,
                  };
                }
                const record = { id: "lut_film", name, size: 33 };
                state.luts.push(record);
                return record;
              }
              case "preset_list":
                return [];
              case "preset_amount_state":
                return { active: false };
              case "plugin:event|listen":
                listeners.set(++next, { event: String(args.event), handler: Number(args.handler) });
                return next;
              case "plugin:event|unlisten":
                listeners.delete(Number(args.eventId));
                return null;
              default:
                return null;
            }
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      });
    },
    { catalog, initialParams, level },
  );
  await page.goto("/");
  await page.locator("[data-open-folder]").click();
}

export async function openDevelopSession(page: Page, initialParams: Record<string, unknown> = {}, level?: Parameters<typeof prepareDevelopSession>[2]) {
  await prepareDevelopSession(page, initialParams, level);
  await page.getByRole("gridcell").first().dblclick();
  await expect(page.locator('[data-panel="edit.basic"]')).toBeVisible();
}
