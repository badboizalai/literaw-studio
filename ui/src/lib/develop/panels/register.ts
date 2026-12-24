// Develop panels -> PanelRegistry (U01 panel-registry.md §2); ids, order and sections come from the manifest.
import type { ParamMeta } from "../../ipc/bindings";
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
  "edit.curve": { minLevel: "advanced", component: () => import("./CurvePanel.svelte") },
  "edit.grading": { minLevel: "advanced", component: () => import("./GradingPanel.svelte") },
  "edit.hsl": { minLevel: "advanced", component: () => import("./HslPanel.svelte") },
  "edit.detail": { minLevel: "advanced", component: () => import("./DetailPanel.svelte") },
  "edit.optics": { minLevel: "advanced", component: () => import("./OpticsPanel.svelte") },
};

export function registerDevelopPanels(registry: PanelRegistry): void {
  manifest.panels.forEach(({ id, toolKey, resetSections }, order) => {
    const panel = PANELS[id];
    if (!panel) return;
    const paramPaths = resetSections.map((s) => `/${s}`);
    registry.register({ id, module: "edit", region: "right", order, toolKey, paramPaths, ...panel });
  });
}
