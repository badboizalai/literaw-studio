// Preset browser -> PanelRegistry: left panel of the Edit module (SPEC-L01 T-L01-12).
import type { PanelRegistry } from "../shell/registry/panels";

export function registerPresetPanel(registry: PanelRegistry): void {
  registry.register({
    id: "edit.preset",
    module: "edit",
    region: "left",
    order: 0,
    minLevel: "basic",
    toolKey: "preset.browser.search",
    paramPaths: [],
    component: () => import("./PresetBrowser.svelte"),
  });
}
