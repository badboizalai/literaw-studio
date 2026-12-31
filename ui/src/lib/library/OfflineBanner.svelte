<!-- Offline folder banner; also refreshes the open folder on F5 and on refocus (REQ-U02-22, -23). -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import { commands, events } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";

  const AWAY_MS = 2000;

  // `offline` is bound by the parent to disable writes (`library.status.offline.disabled_reason`).
  let { folderId, offline = $bindable(false) }: { folderId: string; offline?: boolean } = $props();

  async function refresh() {
    const id = folderId;
    try {
      await unwrap(commands.libRefresh(id));
      if (id === folderId) offline = false;
    } catch (e) {
      const code = (e as { code?: string }).code;
      if (id !== folderId) return;
      if (code === "E_NOT_FOUND" || code === "E_PERMISSION") offline = true;
      else console.warn(e);
    }
  }

  // A newly opened folder starts online and is checked at once.
  $effect(() => {
    void folderId;
    untrack(() => {
      offline = false;
      void refresh();
    });
  });

  onMount(() => {
    let leftAt: number | undefined;
    const blur = () => (leftAt = Date.now());
    const focus = () => {
      if (leftAt !== undefined && Date.now() - leftAt >= AWAY_MS) void refresh();
      leftAt = undefined;
    };
    const keydown = (e: KeyboardEvent) => {
      if (e.key !== "F5") return;
      // The webview would reload the app.
      e.preventDefault();
      if (!e.repeat) void refresh();
    };
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    window.addEventListener("keydown", keydown);
    const unlisten = events.libChanged.listen(({ payload }) => {
      if (payload.folderId === folderId && payload.reason === "offline") offline = true;
    }).catch(console.warn);
    return () => {
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
      window.removeEventListener("keydown", keydown);
      void unlisten.then((stop) => stop?.()).catch(console.warn);
    };
  });
</script>

{#if offline}
  <div role="alert" data-offline-banner>
    <!-- tabindex makes the tooltip reachable by keyboard. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <span tabindex="0" use:help={"library.status.offline"}>{t("library.status.offline.label")}</span>
    <button type="button" use:help={"library.file.refresh"} onclick={refresh}>
      {t("library.file.refresh.label")}
    </button>
  </div>
{/if}
