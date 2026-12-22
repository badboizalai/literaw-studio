<script module lang="ts">
  import type { ModuleId } from "../shell/registry/panels";
  import { DEFAULT_SHORTCUTS, type ShortcutAction, type ShortcutSpec } from "../shell/registry/shortcuts";

  export type ZoomAction = "toggle" | "fit" | "actual" | "in" | "out";

  // Registry chỉ nhận một phạm vi mỗi hành động: để `global` và chặn theo module ở `enabledWhen`.
  const spec = (actionId: string, key: string, toolKey: string): ShortcutSpec => ({
    actionId,
    keys: [key],
    scope: "global",
    toolKey,
  });
  const SPECS: [ZoomAction, ShortcutSpec][] = [
    ["toggle", DEFAULT_SHORTCUTS.find((a) => a.actionId === "view.zoom_toggle")!],
    ["fit", spec("view.zoom_fit", "Ctrl+Digit0", "view.zoom.fit")],
    ["actual", spec("view.zoom_actual", "Ctrl+Digit1", "view.zoom.actual")],
    ["in", spec("view.zoom_in", "Ctrl+Equal", "view.zoom.in")],
    ["out", spec("view.zoom_out", "Ctrl+Minus", "view.zoom.out")],
  ];
  const CANVAS_MODULES: readonly ModuleId[] = ["edit", "retouch", "effects"];

  /** Hành động để shell đăng ký một lần vào ShortcutRegistry; `controls` = instance đang hiển thị. */
  export function zoomShortcuts(
    controls: () => { act(action: ZoomAction): void } | undefined,
    module: () => ModuleId,
  ): ShortcutAction[] {
    return SPECS.map(([action, s]) => ({
      ...s,
      enabledWhen: () => CANVAS_MODULES.includes(module()) && controls() !== undefined,
      run: () => controls()?.act(action),
    }));
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import { keyParts } from "../shell/ModuleTabs.svelte";
  import type { CanvasToolHost } from "./tools/CanvasToolHost";
  import { zoomPercent, type ViewTransform } from "./transform";
  import { attachNavigation, createViewportSync, type SendViewport } from "./viewportSync";
  import { toggleFitActual, zoomPreset, zoomStep, type ZoomPreset } from "./zoom";

  interface Props {
    sessionId: string;
    view?: ViewTransform;
    send: SendViewport;
    /** Phần tử bao canvas, nhận kéo/cuộn/mũi tên. */
    surface?: HTMLElement;
    tools?: CanvasToolHost;
    /** Cho `view.status.zoom` (1 = 100 %); `undefined` khi gỡ. */
    onzoom?: (zoom: number | undefined) => void;
  }
  let { sessionId, view = $bindable(), send, surface, tools, onzoom }: Props = $props();

  const PRESETS: ZoomPreset[] = ["fit", "fill", "actual", "double"];
  let sync = $state.raw<ReturnType<typeof createViewportSync>>();
  let navigation: ReturnType<typeof attachNavigation> | undefined;

  export function act(action: ZoomAction) {
    if (!view) return;
    if (action === "toggle") view = toggleFitActual(view, navigation?.cursor());
    else if (action === "in" || action === "out") view = zoomStep(view, action === "in" ? 1 : -1);
    else view = zoomPreset(view, action);
  }

  $effect(() => {
    const next = createViewportSync(sessionId, send);
    sync = next;
    return next.dispose;
  });
  $effect(() => {
    if (!view) return;
    sync?.push(view);
    onzoom?.(view.scale * view.dpr);
  });
  $effect(() => {
    if (!surface) return;
    navigation = attachNavigation(surface, {
      view: () => view,
      setView: (next) => (view = next),
      toolActive: () => !!tools?.active,
    });
    return navigation.detach;
  });
  onDestroy(() => onzoom?.(undefined));

  const shortcut = (action: string) => {
    const found = SPECS.find(([a]) => a === action);
    return found && keyParts(found[1].keys[0]);
  };
  function pick(e: Event & { currentTarget: HTMLSelectElement }) {
    if (view) view = zoomPreset(view, e.currentTarget.value as ZoomPreset);
    e.currentTarget.value = "";
  }
</script>

{#snippet step(action: "in" | "out", sign: string)}
  <button
    type="button"
    data-zoom={action}
    aria-label={tTool(`view.zoom.${action}`, "label")}
    use:help={{ key: `view.zoom.${action}`, shortcut: shortcut(action) }}
    disabled={!view}
    onclick={() => act(action)}>{sign}</button
  >
{/snippet}

<div class="zoom">
  {@render step("out", "−")}
  <select
    aria-label={tTool("view.zoom.menu", "label")}
    use:help={"view.zoom.menu"}
    disabled={!view}
    onchange={pick}
  >
    <option value="" hidden>{view ? `${Math.round(zoomPercent(view))}%` : ""}</option>
    {#each PRESETS as preset (preset)}
      <option value={preset}>{tTool(`view.zoom.${preset}`, "label")}</option>
    {/each}
  </select>
  {@render step("in", "+")}
</div>

<style>
  .zoom {
    display: flex;
    gap: var(--sp-1);
  }
</style>
