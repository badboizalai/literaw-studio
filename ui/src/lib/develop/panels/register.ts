// Develop panels -> PanelRegistry (U01 panel-registry.md §2); ids, order and sections come from the manifest.
import { commands, type ParamMeta } from "../../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
import { dialogs } from "../../shell/hosts/DialogHost.svelte";
import { showIpcError } from "../../shell/hosts/showIpcError";
import type { PanelRegistry, UiLevel } from "../../shell/registry/panels";
import manifest from "../catalog/manifest.develop.json";
import type { ParamCommitter } from "../params/commit";
import type { DevelopParamStore } from "../params/paramStore.svelte";

/** What the panel host passes to every Develop panel. */
export interface DevelopPanelProps {
  catalog: readonly ParamMeta[];
  store: Pick<DevelopParamStore, "get">;
  committer: Pick<ParamCommitter, "begin" | "push" | "end">;
}

const PANELS: Record<string, { minLevel: UiLevel; component: () => Promise<unknown> }> = {
  "edit.profile": { minLevel: "basic", component: () => import("./ProfilePanel.svelte") },
  "edit.basic": { minLevel: "basic", component: () => import("./BasicPanel.svelte") },
  "edit.color": { minLevel: "basic", component: () => import("./ColorPanel.svelte") },
  "edit.curve": { minLevel: "advanced", component: () => import("./CurvePanel.svelte") },
  "edit.grading": { minLevel: "advanced", component: () => import("./GradingPanel.svelte") },
  "edit.hsl": { minLevel: "advanced", component: () => import("./HslPanel.svelte") },
  "edit.detail": { minLevel: "advanced", component: () => import("./DetailPanel.svelte") },
  "edit.optics": { minLevel: "advanced", component: () => import("./OpticsPanel.svelte") },
  "edit.effects": { minLevel: "basic", component: () => import("./EffectsPanel.svelte") },
  "edit.crop": { minLevel: "basic", component: () => import("./CropPanel.svelte") },
};

export function registerDevelopPanels(registry: PanelRegistry): void {
  manifest.panels.forEach(({ id, toolKey, resetSections }, order) => {
    const panel = PANELS[id];
    if (!panel) return;
    const paramPaths = resetSections.map((s) => `/${s}`);
    registry.register({ id, module: "edit", region: "right", order, toolKey, paramPaths, ...panel });
  });
}

export const panelManifest = (id: string) => manifest.panels.find((p) => p.id === id)!;

/** Auto tone without WB (REQ-U03-25); shared by the button and `Ctrl+U`. */
export async function autoTone(committer: Pick<ParamCommitter, "apply">, sessionId: string): Promise<void> {
  try {
    await committer.apply(await unwrap(commands.devAutoTone(sessionId, false)), "auto");
  } catch (e) {
    showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
  }
}

/** Asks first (REQ-U03-13); shared by the panel button and the Edit menu. */
export async function resetAll(committer: Pick<ParamCommitter, "reset">): Promise<void> {
  const ok = await dialogs.confirm({
    titleKey: "common.dialog.confirm_reset.title",
    bodyKey: "common.dialog.confirm_reset.body",
    primaryKey: "edit.panel.reset_all.label",
    cancelKey: "common.button.cancel",
    danger: true,
  });
  if (ok) await committer.reset("all");
}
