<script module lang="ts">
  import type { DegradeReason } from "../ipc/bindings";

  type Reason = DegradeReason | "no_gpu";

  // Module level: "once per session" means the app run, not one mount (REQ-U01-19).
  const seen: Reason[] = [];
  let queue = $state.raw<Reason[]>([]);

  export const degraded = {
    show(reason: Reason): void {
      if (seen.includes(reason)) return;
      seen.push(reason);
      queue = [...queue, reason];
    },
    reset(): void {
      seen.length = 0;
      queue = [];
    },
  };
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { t, tTool } from "../i18n";
  import { commands, events } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";

  onMount(() => {
    const unlisten = events.devDegraded.listen((e) => degraded.show(e.payload.reason)).catch(console.warn);
    unwrap(commands.appGetInfo()).then(
      (info) => info.gpu || degraded.show("no_gpu"),
      console.warn,
    );
    return () => void unlisten.then((stop) => stop?.()).catch(console.warn);
  });

  function openGuide() {
    const sourceKey = "view.status.gpu";
    const detail = { anchor: tTool(sourceKey, "guide_anchor"), sourceKey };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  }
</script>

{#if queue.length}
  <div class="banner" role="status" data-degraded={queue[0]}>
    <span>{t(`common.shell.degraded.${queue[0]}`)}</span>
    <button type="button" data-help-key="common.button.learn_more" onclick={openGuide}
      >{t("common.button.learn_more")}</button
    >
    <button type="button" data-help-key="common.button.close" onclick={() => (queue = queue.slice(1))}
      >{t("common.button.close")}</button
    >
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    background: var(--bg-elevated);
    border: 1px solid var(--warning);
    border-radius: var(--r-md);
  }
  span {
    flex: 1;
  }
</style>
