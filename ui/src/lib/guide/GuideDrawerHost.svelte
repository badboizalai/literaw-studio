<script lang="ts">
  import { onMount, tick, type Component, type Snippet } from "svelte";
  import { helpController } from "../help/help.action";
  import type { ModuleId, PanelRegistry, UiLevel } from "../shell/registry/panels";
  import { moduleAnchors, type GuideRef } from "./moduleAnchors";
  import type { TrySession } from "./tryResolver";

  interface GuideDrawerExports {
    open(ref?: GuideRef, origin?: { sourceKey?: string; returnFocus?: HTMLElement }): Promise<void>;
  }
  interface GuideDrawerProps {
    space: number;
    registry: PanelRegistry;
    level: UiLevel;
    ontry: (session: TrySession) => void | Promise<void>;
    panel: HTMLDivElement | undefined;
    overlay?: boolean;
  }

  let { module, space, children, registry, level, ontry, onerror, loadDrawer = () => import("./GuideDrawer.svelte") }: {
    module: ModuleId;
    space: number;
    children: Snippet;
    registry: PanelRegistry;
    level: UiLevel;
    ontry: (session: TrySession) => void | Promise<void>;
    onerror?: (error: unknown) => void;
    loadDrawer?: () => Promise<{ default: Component<GuideDrawerProps, GuideDrawerExports> }>;
  } = $props();

  let panel = $state<HTMLDivElement>();
  let overlay = $state(false);
  let Drawer = $state.raw<Component<GuideDrawerProps, GuideDrawerExports> | null>(null);
  let drawer = $state.raw<GuideDrawerExports>();
  let loading: Promise<{ default: Component<GuideDrawerProps, GuideDrawerExports> }> | undefined;
  let pending: { anchor?: GuideRef; sourceKey?: string; returnFocus?: HTMLElement } | undefined;

  let helpEvent = false;
  let clearHelpEvent: ReturnType<typeof setTimeout>;

  onMount(() => {
    window.addEventListener("help:open-guide", onHelp);
    window.addEventListener("keydown", onWindowKey);
    return () => {
      window.removeEventListener("help:open-guide", onHelp);
      window.removeEventListener("keydown", onWindowKey);
      clearTimeout(clearHelpEvent);
      pending = undefined;
    };
  });

  async function requestOpen(anchor?: GuideRef, sourceKey?: string) {
    const active = document.activeElement;
    const returnFocus = active instanceof HTMLElement ? active : undefined;
    if (drawer) {
      await drawer.open(anchor, { sourceKey, returnFocus });
      return;
    }
    pending = { anchor, sourceKey, returnFocus };
    if (!Drawer) {
      try {
        loading ??= loadDrawer();
        const mod = await loading;
        Drawer = mod.default;
      } catch (error) {
        loading = undefined;
        pending = undefined;
        onerror?.(error);
        return;
      }
    }
    await tick();
    const next = pending;
    pending = undefined;
    const mounted = drawer as GuideDrawerExports | undefined;
    if (next && mounted) {
      await mounted.open(next.anchor, { sourceKey: next.sourceKey, returnFocus: next.returnFocus });
    }
  }

  function onHelp(event: Event) {
    const detail = (event as CustomEvent<{ anchor?: GuideRef; sourceKey?: string }>).detail;
    helpEvent = true;
    clearTimeout(clearHelpEvent);
    // A native event can run microtasks between F05's capture listener and our bubble listener.
    clearHelpEvent = setTimeout(() => { helpEvent = false; }, 0);
    void requestOpen(detail?.anchor, detail?.sourceKey);
  }

  function onWindowKey(event: KeyboardEvent) {
    if (event.key !== "F1" || event.repeat) return;
    event.preventDefault();
    const openModule = () => {
      if (!helpEvent && helpController.state.phase !== "l2") void requestOpen(moduleAnchors[module]);
      helpEvent = false;
    };
    if (helpEvent || helpController.state.phase === "l2") {
      helpEvent = false;
      return;
    }
    // Synthetic events dispatched directly on window run listeners in registration order (AT_TARGET).
    if (event.target === window) queueMicrotask(openModule);
    else openModule();
  }
</script>

<div class="right">
  <div class="panel" inert={overlay} bind:this={panel}>
    {@render children()}
  </div>
  {#if Drawer}
    <Drawer bind:this={drawer} bind:overlay {space} {registry} {level} {ontry} {panel} />
  {/if}
</div>

<style>
  .right { display: flex; height: 100%; position: relative; }
  .panel { display: flex; min-height: 0; }
</style>
