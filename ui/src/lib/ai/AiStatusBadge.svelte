<!-- Status bar AI badge; toasts the GPU -> CPU fallback once per session (REQ-M02-13). -->
<script module lang="ts">
  let fallbackToasted = false;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t } from "../i18n";
  import { commands, events } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";
  import { toasts } from "../shell/hosts/ToastHost.svelte";

  let runtime = $state<"gpu" | "cpu" | "cpu_fallback">();
  let download = $state<{ jobId: string; percent: number }>();
  let revoked = $state.raw<string[]>([]);

  const text = $derived(
    download
      ? t("common.status.ai.downloading", { percent: download.percent })
      : revoked.length
        ? t("common.status.ai.revoked")
        : runtime && t(`common.status.ai.${runtime}`),
  );

  onMount(() => {
    const end = ({ payload }: { payload: { jobId: string } }) => {
      if (download?.jobId === payload.jobId) download = undefined;
    };
    const unlisten = [
      events.aiRuntimeChanged.listen(({ payload }) => {
        const fallback = payload.reason === "cpu_fallback" || payload.reason === "device_lost";
        if (payload.provider !== "cpu") runtime = "gpu";
        else runtime = fallback ? "cpu_fallback" : "cpu";
        if (runtime !== "cpu_fallback" || fallbackToasted) return;
        fallbackToasted = true;
        toasts.show({ messageKey: "common.toast.ai_cpu_fallback", severity: "warning" });
      }),
      events.aiModelState.listen(({ payload: { modelId, state } }) => {
        revoked = revoked.filter((id) => id !== modelId);
        if (state === "revoked") revoked = [...revoked, modelId];
      }),
      events.jobProgress.listen(({ payload: p }) => {
        if (p.kind === "download" && p.total > 0)
          download = { jobId: p.jobId, percent: Math.floor((p.done / p.total) * 100) };
      }),
      events.jobDone.listen(end),
      events.jobFailed.listen(end),
      events.jobCancelled.listen(end),
    ].map((listener) => listener.catch(console.warn));
    unwrap(commands.aiGetRuntime()).then((r) => {
      // An event that arrived first is newer than this snapshot.
      if (r.provider) runtime ??= r.provider !== "cpu" ? "gpu" : r.degraded ? "cpu_fallback" : "cpu";
    }, console.warn);
    return () => {
      for (const u of unlisten) void u.then((stop) => stop?.()).catch(console.warn);
    };
  });
</script>

<!-- tabindex makes the tooltip reachable by keyboard. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
{#if text}
  <span tabindex="0" role="status" data-status="ai" use:help={"view.status.ai"}>{text}</span>
{/if}
