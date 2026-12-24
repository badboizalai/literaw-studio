<!-- Settings > AI (REQ-M02-22). Values are owned by the settings store (U09): props in, `onchange` out. -->
<script lang="ts">
  import { onMount } from "svelte";
  import meta from "../../../../locales/_meta.json";
  import { help } from "../help/help.action";
  import { locale, t, tTool } from "../i18n";
  import { formatBytes } from "../i18n/format";
  import { commands, type AiAdapterDto } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { dialogs } from "../shell/hosts/DialogHost.svelte";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import { toasts } from "../shell/hosts/ToastHost.svelte";

  interface Props {
    value: { provider: "auto" | "gpu" | "cpu"; adapter: string; force_fp32: boolean; air_gapped: boolean };
    onchange: (key: string, value: string | boolean) => void;
  }
  let { value, onchange }: Props = $props();

  let adapters = $state.raw<AiAdapterDto[]>([]);

  function report(e: unknown) {
    if (e instanceof LiteRawError) showIpcError(e.ipc);
    else console.warn(e);
  }

  async function retryGpu() {
    try {
      await unwrap(commands.aiResetHealth());
      toasts.show({ messageKey: "common.toast.ai_health_reset", severity: "info" });
    } catch (e) {
      report(e);
    }
  }

  async function purgeFaceData() {
    const ok = await dialogs.confirm({
      titleKey: "common.dialog.purge_face_data.title",
      bodyKey: "common.dialog.purge_face_data.body",
      primaryKey: "common.button.delete",
      cancelKey: "common.button.cancel",
      danger: true,
    });
    if (!ok) return;
    try {
      const { freedBytes } = await unwrap(commands.aiCachePurge());
      const size = formatBytes(freedBytes, meta[locale.current as keyof typeof meta].intl);
      toasts.show({ messageKey: "common.toast.ai_face_data_purged", params: { size }, severity: "info" });
    } catch (e) {
      report(e);
    }
  }

  onMount(() => void unwrap(commands.aiListAdapters()).then((list) => (adapters = list), report));
</script>

<div class="settings">
  <label use:help={"common.settings.ai.provider"}>
    {tTool("common.settings.ai.provider", "label")}
    <select
      data-help-key="common.settings.ai.provider"
      value={value.provider}
      onchange={(e) => onchange("ai.provider", e.currentTarget.value)}
    >
      {#each ["auto", "gpu", "cpu"] as option (option)}
        <option value={option}>{t(`common.settings.ai_provider.${option}`)}</option>
      {/each}
    </select>
  </label>
  <label use:help={"common.settings.ai.adapter"}>
    {tTool("common.settings.ai.adapter", "label")}
    <select
      data-help-key="common.settings.ai.adapter"
      value={value.adapter}
      onchange={(e) => onchange("ai.adapter", e.currentTarget.value)}
    >
      <option value="follow_pipeline">{t("common.settings.ai_adapter.follow_pipeline")}</option>
      {#each adapters as a (a.luidHash)}
        <option value={a.luidHash} disabled={a.blocked}>{a.name}</option>
      {/each}
    </select>
  </label>
  <label use:help={"common.settings.ai.force_fp32"}>
    <input
      type="checkbox"
      data-help-key="common.settings.ai.force_fp32"
      checked={value.force_fp32}
      onchange={(e) => onchange("ai.force_fp32", e.currentTarget.checked)}
    />
    {tTool("common.settings.ai.force_fp32", "label")}
  </label>
  <label use:help={"common.settings.ai.air_gapped"}>
    <input
      type="checkbox"
      data-help-key="common.settings.ai.air_gapped"
      checked={value.air_gapped}
      onchange={(e) => onchange("privacy.air_gapped", e.currentTarget.checked)}
    />
    {tTool("common.settings.ai.air_gapped", "label")}
  </label>
  <button
    type="button"
    data-help-key="common.settings.ai.retry_gpu"
    use:help={"common.settings.ai.retry_gpu"}
    onclick={retryGpu}>{tTool("common.settings.ai.retry_gpu", "label")}</button
  >
  <button
    type="button"
    class="danger"
    data-help-key="common.settings.ai.purge_face_data"
    use:help={"common.settings.ai.purge_face_data"}
    onclick={purgeFaceData}>{tTool("common.settings.ai.purge_face_data", "label")}</button
  >
</div>

<style>
  .settings {
    display: grid;
    justify-items: start;
    gap: var(--sp-3);
    color: var(--text-primary);
  }
  .danger {
    color: var(--danger);
  }
</style>
