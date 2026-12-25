<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../../help/help.action";
  import { t } from "../../i18n";
  import { isReserved, recordCombo, type KeyCombo } from "./overrides";

  interface Props {
    /** Optional predicate allowing an action's own reserved combo. */
    allowReserved?: (combo: KeyCombo) => boolean;
    oncapture: (combo: KeyCombo) => void;
    oncancel: () => void;
  }
  let { allowReserved, oncapture, oncancel }: Props = $props();

  let box: HTMLDivElement;
  let composing = $state(false);
  let error = $state<string>();

  onMount(() => {
    box.focus();
    box.addEventListener("keydown", onkeydown);
    return () => box.removeEventListener("keydown", onkeydown);
  });

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (composing || event.isComposing || event.keyCode === 229) return;
    event.preventDefault();

    if ((event.key === "Escape" || event.code === "Escape") && !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
      oncancel();
      return;
    }

    const combo = recordCombo(event, composing);
    if (!combo || (isReserved(combo) && !allowReserved?.(combo))) {
      error = t("common.settings.shortcuts.reserved");
      return;
    }

    error = undefined;
    oncapture(combo);
  }
</script>

<div class="capture">
  <div
    bind:this={box}
    class="box"
    role="textbox"
    aria-readonly="true"
    aria-label={t("common.settings.shortcuts.press_keys")}
    tabindex="0"
    oncompositionstart={() => (composing = true)}
    oncompositionend={() => (composing = false)}
  >
    {t("common.settings.shortcuts.press_keys")}
  </div>
  <button
    type="button"
    data-help-key="common.settings.shortcuts.assign"
    {@attach (node) => help(node, "common.settings.shortcuts.assign").destroy}
    onclick={oncancel}>{t("common.button.cancel")}</button
  >
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</div>

<style>
  .capture {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .box {
    padding: var(--sp-1) var(--sp-2);
    border: 2px solid var(--accent);
    border-radius: var(--r-sm, 4px);
    background: var(--bg-panel);
    color: var(--text-primary);
  }
  .error {
    margin: 0;
    flex-basis: 100%;
    color: var(--danger);
    font-size: 0.875em;
  }
</style>
