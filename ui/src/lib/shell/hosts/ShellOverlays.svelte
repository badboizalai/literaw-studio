<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import ModelDownloadDialog from "../../ai/ModelDownloadDialog.svelte";
  import CrashNotice from "../../diagnostics/CrashNotice.svelte";
  import DiagnosticsDialog from "../../diagnostics/DiagnosticsDialog.svelte";
  import ConflictDialog from "../../export/ConflictDialog.svelte";
  import { commands, events, type CrashReport, type JobId } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import DegradedBanner from "../DegradedBanner.svelte";
  import { showIpcError } from "./showIpcError";

  let ConsentDialog = $state.raw<typeof import("../../privacy/ConsentDialog.svelte").default>();
  let safeMode = $state(false);
  let crashReports = $state.raw<CrashReport[]>([]);
  let diagnosticsOpen = $state(false);
  let conflicts = $state.raw<{ jobId: JobId; name: string }[]>([]);
  let resolving = false;
  const conflict = $derived(conflicts[0]);

  function reportError(error: unknown) {
    if (error instanceof LiteRawError) showIpcError(error.ipc);
    else console.warn(error);
  }

  const pick = (directory: boolean) =>
    invoke<string | null>("plugin:dialog|open", { options: { multiple: false, directory } }).catch((error) => {
      reportError(error);
      return null;
    });

  async function refreshCrashes() {
    crashReports = await unwrap(commands.appCrashList());
  }

  function clearConflict(jobId: JobId) {
    conflicts = conflicts.filter((item) => item.jobId !== jobId);
  }

  async function resolveConflict(choice: "rename" | "skip" | "overwrite", applyAll: boolean) {
    const active = conflict;
    if (!active || resolving) return;
    resolving = true;
    try {
      await unwrap(commands.expResolveConflict(active.jobId, choice, applyAll));
      conflicts = conflicts.filter((item) => item !== active);
    } catch (error) {
      reportError(error);
    } finally {
      resolving = false;
    }
  }

  onMount(() => {
    void import("../../privacy/ConsentDialog.svelte").then((m) => { ConsentDialog = m.default; }).catch(console.warn);
    void unwrap(commands.appGetState()).then((state) => { safeMode = state.safeMode; }).catch(console.warn);
    void refreshCrashes().catch(console.warn);

    const finished = ({ payload }: { payload: { jobId: JobId } }) => clearConflict(payload.jobId);
    const listeners = [
      events.appCrashPending.listen(() => void refreshCrashes().catch(console.warn)),
      events.jobPaused.listen(({ payload }) => {
        if (payload.reason !== "conflict") return;
        void unwrap(commands.expPendingPrompt(payload.jobId))
          .then((prompt) => {
            const name = prompt.candidateName;
            if (name) conflicts = [
              ...conflicts.filter((item) => item.jobId !== payload.jobId),
              { jobId: payload.jobId, name },
            ];
          })
          .catch(reportError);
      }),
      events.jobDone.listen(finished),
      events.jobFailed.listen(finished),
      events.jobCancelled.listen(finished),
    ];
    for (const listener of listeners) listener.catch(console.warn);
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop()).catch(console.warn);
    };
  });
</script>

<div class="banners">
  <DegradedBanner />
  {#if crashReports.length > 0 || safeMode}
    <CrashNotice
      reports={diagnosticsOpen ? [] : crashReports}
      {safeMode}
      onCreateBundle={() => (diagnosticsOpen = true)}
      onDismiss={() => (crashReports = [])}
      onClose={() => (crashReports = [])}
    />
  {/if}
</div>
<ModelDownloadDialog pickFile={() => pick(false)} />
{#if ConsentDialog}<ConsentDialog />{/if}
{#if diagnosticsOpen}
  <DiagnosticsDialog open pickDir={() => pick(true)} onClose={() => (diagnosticsOpen = false)} />
{/if}
{#if conflict}
  {#key conflict}
    <ConflictDialog name={conflict.name} onresolve={(choice, applyAll) => void resolveConflict(choice, applyAll)} />
  {/key}
{/if}

<style>
  .banners {
    position: absolute;
    inset: 0 0 auto;
    z-index: 5;
  }

  .banners:empty {
    display: none;
  }
</style>
