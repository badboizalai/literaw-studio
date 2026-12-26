<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import { commands } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import type { ModuleId } from "../../shell/registry/panels";
  import { openSample } from "../samples";
  import { watchTourSignals } from "../signals.svelte";
  import Spotlight from "./Spotlight.svelte";
  import { createTourEngine, tour } from "./tourEngine";

  let { select, onclose }: { select: (module: ModuleId) => void; onclose: () => void } = $props();
  let engine = $state.raw<ReturnType<typeof createTourEngine>>();
  let step = $state.raw<NonNullable<typeof engine>["step"]>();
  let started = $state(false);
  let target = $state.raw<HTMLElement>();
  let panel = $state<HTMLElement>();
  let opener: HTMLElement | null = null;
  let lastTarget: HTMLElement | undefined;

  function sync() {
    if (!engine || step === engine.step) return;
    target = undefined;
    step = engine.step;
    if (step) select(step.module);
  }

  onMount(() => {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    let active = true;
    let stop: (() => void) | undefined;
    void (async () => {
      const samples = await unwrap(commands.samplesList());
      if (!active) return;
      const sample = samples.find(({ id }) => id === tour.sampleId) ?? samples[0];
      if (!sample) {
        onclose();
        return;
      }
      engine = createTourEngine(sample.hasFace);
      const signals = watchTourSignals((signal) => {
        engine?.signal(signal);
        sync();
      }, (dragging) => {
        engine?.setDragging(dragging);
        sync();
      });
      stop = signals.stop;
      sync();
      started = true;
      await tick();
      if (!active) return;
      panel?.focus({ preventScroll: true });
      const opened = await openSample(sample.id);
      if (!active) return;
      signals.watchImage(opened);
      engine.signal({ event: "sample:opened" });
      sync();
    })().catch((error: unknown) => {
      if (!active) return;
      showIpcError(error instanceof LiteRawError ? error.ipc : normalizeError(error));
      onclose();
    });
    return () => {
      active = false;
      stop?.();
    };
  });

  $effect(() => {
    const current = step;
    if (!current) return;
    const spec = current.target;
    // The shell's main region hosts the canvas even before the image session is available.
    const selectors = "region" in spec
      ? ['[data-region="canvas"]', 'main[data-region="main"]']
      : spec.helpKeys.map((key) => `[data-help-key="${key}"]`);
    let previous: HTMLElement | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const expire = () => {
      if (step === current && !previous) skip();
    };
    function find() {
      if (step !== current) return;
      const found = selectors.flatMap((selector) => [...document.querySelectorAll<HTMLElement>(selector)])
        .find((node) => !node.closest("[hidden], [inert]") && node.getClientRects().length > 0 &&
          getComputedStyle(node).visibility === "visible");
      if (found === previous) return;
      clearTimeout(timer);
      previous = found;
      target = found;
      if (found) lastTarget = found;
      else timer = setTimeout(expire, 3000);
      engine?.targetFound(Boolean(found));
      sync();
    }
    const observer = new MutationObserver(find);
    observer.observe(document.body, { subtree: true, childList: true, attributes: true });
    timer = setTimeout(expire, 3000);
    untrack(find);
    return () => {
      observer.disconnect();
      clearTimeout(timer);
    };
  });

  function skip() {
    engine?.skip();
    sync();
  }

  function close() {
    const focusable = "button, input, select, textarea, a[href], [tabindex]";
    const anchor = target ?? lastTarget;
    const control = anchor?.matches(focusable) ? anchor : anchor?.querySelector<HTMLElement>(focusable);
    const destination = control?.isConnected && !control.closest("[hidden], [inert]") ? control : opener;
    destination?.focus({ preventScroll: true });
    onclose();
  }

  function onkeydown(event: KeyboardEvent) {
    if (!started || event.key !== "Escape" || event.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
    event.preventDefault();
    close();
  }
</script>

<svelte:window {onkeydown} />

{#if started}
  {#if target && panel}<Spotlight {target} {panel} />{/if}
  <div
    class="tour"
    role="dialog"
    aria-labelledby="tour-title"
    tabindex="-1"
    bind:this={panel}
    onkeydown={(event) => { if (event.key === "Tab") event.stopPropagation(); }}
  >
    <div aria-live="polite">
      <h2 id="tour-title">{t(step?.titleKey ?? "common.tour.finished")}</h2>
      {#if step}
        <p>{t(step.bodyKey)}</p>
      {:else if engine?.skipped.length}
        <p>{t("common.tour.skipped_steps", { count: engine.skipped.length })}</p>
        <ul>
          {#each tour.steps.filter(({ id }) => engine?.skipped.includes(id)) as skipped (skipped.id)}
            <li>{t(skipped.titleKey)}</li>
          {/each}
        </ul>
      {/if}
    </div>
    <div class="actions">
      {#if step}
        <button type="button" data-help-key="common.onboarding.tour_skip_step"
          {@attach (node) => help(node, "common.onboarding.tour_skip_step").destroy} onclick={skip}
        >{tTool("common.onboarding.tour_skip_step", "label")}</button>
      {/if}
      <button type="button" data-help-key="common.onboarding.tour_exit"
        {@attach (node) => help(node, "common.onboarding.tour_exit").destroy} onclick={close}
      >{step ? tTool("common.onboarding.tour_exit", "label") : t("common.button.done")}</button>
    </div>
  </div>
{/if}

<style>
  .tour {
    position: fixed;
    inset: auto 1rem 1rem auto;
    z-index: 60;
    box-sizing: border-box;
    width: max-content;
    max-width: min(22rem, calc(100vw - 2rem), var(--tour-width, 100vw));
    max-height: min(calc(100vh - 2rem), var(--tour-height, 100vh));
    padding: var(--sp-3);
    overflow: auto;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
  h2 { margin: 0; font-size: var(--fs-lg); }
  .actions { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
</style>
