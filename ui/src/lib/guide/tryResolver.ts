import type { PanelManifest } from "../develop/catalog/coverage";
import developManifest from "../develop/catalog/manifest.develop.json";
import { commands, type ParamMeta } from "../ipc/bindings";
import { unwrap } from "../ipc/client";
import { loadCatalog } from "../params/catalog";
import type { PanelRegistry, UiLevel } from "../shell/registry/panels";
import { loadUiSnapshot } from "../shell/stores/resync";

type TryReason = "common.guide.try_needs_image" | "common.shell.coming_soon" |
  "common.guide.try_needs_basic" | "common.guide.try_needs_advanced";

export type TrySession = { id: string; catalog: ParamMeta[] };
export type TryResolution = { panelId: string } | { reason: TryReason };
const manifest: PanelManifest = developManifest;
const levels: readonly UiLevel[] = ["oneclick", "basic", "advanced"];

export async function loadTrySession(): Promise<TrySession | undefined> {
  const state = await unwrap(commands.appGetState());
  const activeId = loadUiSnapshot().activeSessionId;
  const id = (state.openSessions.find((session) => session.sessionId === activeId) ?? state.openSessions[0])?.sessionId;
  if (id) return { id, catalog: await loadCatalog(id) };
}

export function resolveTry(key: string, session: TrySession | undefined, registry: PanelRegistry, level: UiLevel): TryResolution {
  if (!session) return { reason: "common.guide.try_needs_image" };

  const now = registry.visible("edit", level, "right");
  const available = [
    ...registry.visible("edit", "advanced", "right"),
    ...registry.visible("edit", "oneclick", "right").filter((panel) => panel.id === "edit.oneclick"),
  ];
  let required: UiLevel | undefined;
  for (const panel of manifest.panels) {
    const items = panel.groups.flatMap((group) => group.items);
    const item = items.find((item) => "toolKey" in item ? item.toolKey === key :
      session.catalog.some((meta) => meta.path === item.path && meta.i18n === key));
    if (panel.toolKey !== key && !item) continue;
    const descriptor = available.find((entry) => entry.id === panel.id);
    if (!descriptor) continue;

    const paths = item ? ("path" in item ? [item.path] : item.paths ?? []) : [];
    const tier = levels.find((tier) => session.catalog.some((meta) => paths.includes(meta.path) && meta.tier === tier));
    const min = Math.max(levels.indexOf(descriptor.minLevel), tier ? levels.indexOf(tier) : 0);
    if (now.includes(descriptor) && levels.indexOf(level) >= min) return { panelId: panel.id };
    // A panel exclusive to One-click has no Basic or Advanced equivalent.
    if (descriptor.maxLevel !== "oneclick") required = levels[min];
  }

  if (required) return { reason: required === "advanced" ? "common.guide.try_needs_advanced" : "common.guide.try_needs_basic" };
  return { reason: "common.shell.coming_soon" };
}

/** The right-hand panel loads asynchronously after switching modules. */
export function focusTryControl(region: HTMLElement, panelId: string, key: string): () => void {
  let target: HTMLElement | undefined;
  let timeout: ReturnType<typeof setTimeout>;
  const observer = new MutationObserver(focus);

  function clear() {
    observer.disconnect();
    clearTimeout(timeout);
    target?.classList.remove("guide-try-highlight");
  }

  function focus() {
    target = [...region.querySelectorAll<HTMLElement>("[data-panel] [data-help-key]")].find((node) =>
      node.dataset.helpKey === key && node.closest<HTMLElement>("[data-panel]")?.dataset.panel === panelId &&
      !node.closest("[hidden], [inert]"));
    if (!target) return false;

    observer.disconnect();
    clearTimeout(timeout);
    target.scrollIntoView?.({ block: "nearest" });
    target.focus({ preventScroll: true });
    target.classList.add("guide-try-highlight");
    timeout = setTimeout(clear, 2000);
    return true;
  }

  if (!focus() && region.isConnected) {
    observer.observe(region, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "inert"] });
    timeout = setTimeout(clear, 2000);
  }
  return clear;
}
