<script lang="ts">
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import type { createAutoSyncStore } from "./store.svelte";

  let { autosync }: { autosync: ReturnType<typeof createAutoSyncStore> } = $props();
  const tool = "batch.autosync.toggle";
</script>

<button type="button" role="switch" aria-checked={autosync.state?.enabled ?? false}
  aria-label={t("batch.autosync.toggle.label")} aria-disabled={!autosync.canToggle}
  data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={autosync.toggle}>
  {autosync.state?.enabled
    ? t("common.batch.autosync_targets", { count: autosync.state.targets })
    : t("batch.autosync.toggle.label")}
</button>

<style>
  button[aria-disabled="true"] { opacity: 0.5; }
  button[aria-checked="true"] {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
