<!-- The two opt-ins of "Apply context", both off (REQ-L04-05). -->
<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands } from "../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";

  let { sessionId, hasPreset, onclose }: { sessionId: string; hasPreset: boolean; onclose: () => void } = $props();

  let panel: HTMLDialogElement;
  let withPreset = $state(false);
  let withRetouch = $state(false);
  let busy = $state(false);
  const uid = $props.id();

  onMount(() => {
    panel.showModal();
    return () => panel.close();
  });

  async function apply(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    try {
      await unwrap(commands.ctxApply(sessionId, { withPreset: withPreset && hasPreset, withRetouch }));
      onclose();
    } catch (e) {
      busy = false;
      showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
    }
  }
</script>

<dialog
  bind:this={panel}
  aria-labelledby={uid}
  oncancel={(event) => {
    event.preventDefault();
    if (!busy) onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id={uid}>{tTool("context.apply.button", "label")}</h2>
  <form onsubmit={apply}>
    <label>
      <input
        type="checkbox"
        bind:checked={withPreset}
        disabled={!hasPreset}
        data-help-key="context.apply.with_preset"
        use:help={"context.apply.with_preset"}
      />
      {tTool("context.apply.with_preset", "label")}
    </label>
    <label>
      <input
        type="checkbox"
        bind:checked={withRetouch}
        data-help-key="context.apply.with_retouch"
        use:help={"context.apply.with_retouch"}
      />
      {tTool("context.apply.with_retouch", "label")}
    </label>
    <button type="submit" disabled={busy} data-help-key="context.apply.button">{t("common.button.ok")}</button>
    <button type="button" disabled={busy} data-help-key="common.button.cancel" onclick={onclose}>{t("common.button.cancel")}</button>
  </form>
</dialog>

<style>
  dialog {
    max-width: min(28rem, 90vw);
    overflow-wrap: anywhere;
  }
  form {
    display: grid;
    gap: var(--sp-3);
  }
  button {
    white-space: normal;
  }
</style>
