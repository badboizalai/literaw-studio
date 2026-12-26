<script lang="ts">
  // REQ-U07-14: Help → "Replay quick tour".
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";
  import CoachReset from "./CoachReset.svelte";

  interface Props {
    onclose: () => void;
    onsetup: () => void;
    onstarttour?: () => void;
  }
  let { onclose, onsetup, onstarttour }: Props = $props();

  let hasSamples = $state(false);
  let panel: HTMLDivElement;

  onMount(() => {
    const opener = document.activeElement;
    panel.querySelector("button")?.focus();
    void unwrap(commands.samplesList())
      .then((list) => (hasSamples = list.length > 0))
      .catch(console.warn);
    return () => opener instanceof HTMLElement && opener.focus();
  });

  function run(action: () => void) {
    onclose();
    action();
  }

  // Keys stay inside the dialog so shell shortcuts cannot act behind it.
  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...panel.querySelectorAll<HTMLButtonElement>("button:not([disabled])")];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }
</script>

<div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
  <div
    bind:this={panel}
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="launcher-title"
    tabindex="-1"
    {onkeydown}
  >
    <h2 id="launcher-title">{t("common.menu.help.tour")}</h2>
    <button
      type="button"
      data-help-key="common.onboarding.launcher_setup"
      use:help={"common.onboarding.launcher_setup"}
      onclick={() => run(onsetup)}>{tTool("common.onboarding.launcher_setup", "label")}</button
    >
    <!-- The tour engine (T-U07-06) passes onstarttour; no dead button until then. -->
    {#if hasSamples && onstarttour}
      <button
        type="button"
        data-help-key="common.onboarding.launcher_tour"
        use:help={"common.onboarding.launcher_tour"}
        onclick={() => run(onstarttour)}>{tTool("common.onboarding.launcher_tour", "label")}</button
      >
    {/if}
    <CoachReset />
    <button type="button" data-help-key="common.button.close" onclick={onclose}>{t("common.button.close")}</button>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    width: min(24rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    overflow: auto;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-xl);
  }
</style>
