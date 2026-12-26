<script lang="ts">
  import { help } from "../../help/help.action";
  import { place } from "../../help/position";
  import { t, tTool } from "../../i18n";
  import type { CoachMark } from "./scheduler";

  interface Props {
    mark: CoachMark;
    target?: HTMLElement | null;
    ondismiss: (disableAll: boolean) => void;
  }
  let { mark, target = null, ondismiss }: Props = $props();

  let box: HTMLElement;
  let pointer: HTMLElement;

  $effect(() => (target ? place(target, box, pointer) : undefined));

  function close(disableAll: boolean) {
    // Return focus only if it was in the mark: closing must not steal it from elsewhere.
    if (box.contains(document.activeElement)) {
      const focusable = "button, input, select, textarea, a[href], [tabindex]";
      (target?.matches(focusable) ? target : target?.querySelector<HTMLElement>(focusable))?.focus();
    }
    ondismiss(disableAll);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (document.querySelector('[aria-modal="true"]')) return;
    event.preventDefault();
    close(false);
  }
</script>

<svelte:window {onkeydown} />

<div
  class="coach"
  class:floating={!target}
  role="dialog"
  aria-labelledby="coach-{mark.id}"
  bind:this={box}
>
  <span class="pointer" bind:this={pointer} hidden={!target}></span>
  <p id="coach-{mark.id}">{t(mark.textKey)}</p>
  <div class="actions">
    <button
      type="button"
      data-help-key="common.onboarding.coach_disable"
      use:help={"common.onboarding.coach_disable"}
      onclick={() => close(true)}>{tTool("common.onboarding.coach_disable", "label")}</button
    >
    <button
      type="button"
      class="primary"
      data-help-key="common.onboarding.coach_got_it"
      use:help={"common.onboarding.coach_got_it"}
      onclick={() => close(false)}>{tTool("common.onboarding.coach_got_it", "label")}</button
    >
  </div>
</div>

<style>
  .coach {
    position: fixed;
    z-index: 60;
    max-width: 280px;
    padding: var(--sp-3);
    background: var(--bg-elevated);
    border: 1px solid var(--accent);
    border-radius: var(--r-md);
  }
  .floating {
    right: var(--sp-4);
    bottom: var(--sp-4);
  }
  .pointer {
    position: absolute;
    width: 8px;
    height: 8px;
    background: var(--bg-elevated);
    transform: rotate(45deg);
  }
  p {
    margin: 0 0 var(--sp-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .primary {
    font-weight: 600;
  }
</style>
