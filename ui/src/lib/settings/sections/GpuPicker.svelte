<script module lang="ts">
  import type { GpuSelftestResult } from "../../ipc/bindings";

  let latestCheck: GpuSelftestResult | undefined;
</script>

<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import { help } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import {
    commands, events, type GpuAdapter_Serialize, type GpuBackend, type IpcError, type OnboardingGpu_Serialize,
  } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import { toasts } from "../../shell/hosts/ToastHost.svelte";
  import { settings } from "../store.svelte";

  const uid = $props.id();
  const prefix = "common.settings.gpu";
  const anchor = "12-cau-hoi-thuong-gap#faq-loi";
  const backendLabel = (backend: GpuBackend | "cpu") => t(`${prefix}.backend_${backend}`);

  let rows = $state.raw<GpuAdapter_Serialize[]>();
  let draft = $state<{ adapter: string; backend?: GpuBackend }>();
  let busy = $state(false);
  let checking = $state(false);
  let { locked = $bindable(false) }: { locked?: boolean } = $props();
  $effect(() => { locked = busy || checking; });
  let loadError = $state<LiteRawError>();
  let savedCheck = $state.raw<OnboardingGpu_Serialize>();
  let check = $state.raw(latestCheck);

  const gpu = $derived(settings.value?.gpu);
  const advanced = $derived(settings.value?.ui.level === "advanced");
  const adapter = $derived(draft?.adapter ?? gpu?.adapter ?? "auto");
  const row = $derived(rows?.find((r) => r.id === adapter));
  const autoBackends = $derived<GpuBackend[]>(rows?.some((r) => !r.blockedReason && r.backends.includes("vulkan"))
    ? ["dx12", "vulkan"] : ["dx12"]);
  const supported = $derived(visibleBackends(adapter === "auto" ? autoBackends : row?.backends ?? []));
  const backend = $derived.by(() => {
    const preferred = draft?.backend ?? gpu?.backend;
    if (preferred && supported.includes(preferred)) return preferred;
    if (draft) return supported[0];
  });
  const canSwitch = $derived(!!draft && !!gpu && !!backend && supported.includes(backend)
    && (adapter === "auto" || (row && !row.blockedReason))
    && (adapter !== gpu.adapter || backend !== gpu.backend));
  const number = $derived(new Intl.NumberFormat(locale.current === "vi" ? "vi-VN" : locale.current));

  function visibleBackends(values: GpuBackend[]) {
    return values.filter((value) => value !== "vulkan" || advanced);
  }

  function asIpcError(cause: unknown) {
    return cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
  }

  $effect(() => {
    // Refresh the active badge when the core publishes a committed selection.
    if (!gpu) return;
    let active = true;
    void unwrap(commands.gpuListAdapters()).then(
      (value) => { if (active) { rows = value; loadError = undefined; } },
      (cause: unknown) => { if (active) loadError = new LiteRawError(asIpcError(cause)); },
    );
    return () => { active = false; };
  });

  $effect(() => {
    let active = true;
    void unwrap(commands.onboardingGetState()).then(
      (value) => { if (active) savedCheck = value.gpu; },
      () => {},
    );
    return () => { active = false; };
  });

  async function runCheck() {
    if (busy || checking) return;
    checking = true;
    try {
      check = latestCheck = await unwrap(commands.appGpuSelftest(3000));
    } catch (cause) {
      showIpcError(asIpcError(cause));
    } finally {
      checking = false;
    }
  }

  async function switchGpu(adapterId: string, targetBackend: GpuBackend) {
    let jobId: string | undefined;
    let finish!: (error?: IpcError) => void;
    const terminal = new Promise<IpcError | undefined>((resolve) => { finish = resolve; });
    const early = new SvelteMap<string, IpcError | undefined>();
    const receive = (id: string, error?: IpcError) => {
      if (!jobId) early.set(id, error);
      else if (jobId === id) finish(error);
    };
    const subscriptions = [
      events.jobDone.listen(({ payload }) => receive(payload.jobId)),
      events.jobFailed.listen(({ payload }) => receive(payload.jobId, payload.error)),
      events.jobCancelled.listen(({ payload }) => receive(payload.jobId)),
    ];
    try {
      await Promise.all(subscriptions);
      jobId = await unwrap(commands.gpuSelect(adapterId, targetBackend));
      // A terminal event can reach the UI before the invoke reply.
      if (early.has(jobId)) finish(early.get(jobId));
      early.clear();
      const error = await terminal;
      if (error) {
        toasts.show({
          messageKey: error.messageKey,
          params: error.params ?? undefined,
          severity: "error",
          guide: { anchor, key: "common.settings.gpu.driver_guide", hintKey: "common.settings.gpu.driver_hint" },
        });
      }
    } catch (cause) {
      showIpcError(asIpcError(cause));
    } finally {
      draft = undefined;
      busy = false;
      for (const subscription of subscriptions) {
        void subscription.then((stop) => stop()).catch(console.warn);
      }
    }
  }

  async function apply() {
    if (!canSwitch || !backend || busy || checking) return;
    const target = { adapter, backend };
    busy = true;
    const confirmed = await dialogs.confirm({
      titleKey: "common.settings.gpu.apply.label",
      bodyKey: "common.settings.gpu.confirm",
      primaryKey: "common.settings.gpu.apply.label",
      cancelKey: "common.button.cancel",
    });
    if (confirmed) await switchGpu(target.adapter, target.backend);
    else busy = false;
  }

  export async function reset() {
    if (!gpu || busy || checking || (gpu.adapter === "auto" && gpu.backend === "dx12")) return;
    busy = true;
    await switchGpu("auto", "dx12");
  }
</script>

<fieldset>
  <legend>{t(`${prefix}.title`)}</legend>

  {#if loadError}
    <p role="alert">{loadError.toMessage(t)}</p>
  {/if}
  {#if rows}
    <ul>
      {#each rows as item (item.id)}
        <li>
          <strong>{item.name}</strong>
          {#if item.inUse}<span>{t(`${prefix}.in_use`)}</span>{/if}
          <div>{t(`${prefix}.details`, {
            vendor: item.vendor,
            kind: t(`${prefix}.kind_${item.id === "warp" ? "software" : item.integrated ? "integrated" : "discrete"}`),
            vram: number.format(item.vramMb),
            tier: item.tier ?? t(`${prefix}.unknown`),
            driver: item.driverVersion ?? t(`${prefix}.unknown`),
          })}</div>
          <div>{visibleBackends(item.backends).map(backendLabel).join(", ")}</div>
          {#if item.blockedReason}
            <div>{t(`${prefix}.blocked`)} <span>{item.blockedReason}</span></div>
          {/if}
        </li>
      {/each}
    </ul>
    <label for={`${uid}-adapter`}>{tTool("common.settings.gpu.adapter", "label")}</label>
    <select id={`${uid}-adapter`} value={adapter} disabled={busy || checking || !gpu}
      data-help-key="common.settings.gpu.adapter"
      {@attach (node) => help(node, "common.settings.gpu.adapter").destroy}
      onchange={({ currentTarget }) => { draft = { adapter: currentTarget.value }; }}>
      <option value="auto">{t(`${prefix}.auto`)}</option>
      {#each rows as item (item.id)}
        <option value={item.id} disabled={!!item.blockedReason}>{item.name}</option>
      {/each}
    </select>
    <label for={`${uid}-backend`}>{tTool("common.settings.gpu.backend", "label")}</label>
    <select id={`${uid}-backend`} value={backend} disabled={busy || checking || !supported.length}
      data-help-key="common.settings.gpu.backend"
      {@attach (node) => help(node, "common.settings.gpu.backend").destroy}
      onchange={({ currentTarget }) => { draft = { adapter, backend: currentTarget.value as GpuBackend }; }}>
      {#if !backend}<option value={undefined} disabled></option>{/if}
      {#each supported as value (value)}
        <option value={value}>{backendLabel(value)}</option>
      {/each}
    </select>
    <button type="button" disabled={!canSwitch || busy || checking} onclick={apply}
      data-help-key="common.settings.gpu.apply"
      {@attach (node) => help(node, "common.settings.gpu.apply").destroy}
    >{tTool("common.settings.gpu.apply", "label")}</button>
  {/if}

  <div role="status">
    {#if check}
      {t(`${prefix}.result`, { name: check.adapterName, ms: number.format(check.ms) })}
    {:else if savedCheck?.adapterName && savedCheck.selftestMs !== undefined}
      {t(`${prefix}.result`, { name: savedCheck.adapterName, ms: number.format(savedCheck.selftestMs) })}
    {:else if savedCheck}
      {t(`${prefix}.verdict_${savedCheck.verdict}`)}
    {/if}
    {#if busy}{t(`${prefix}.switching`)}{/if}
  </div>
  <button type="button" disabled={busy || checking} onclick={runCheck}
    data-help-key="common.settings.gpu.selftest"
    {@attach (node) => help(node, "common.settings.gpu.selftest").destroy}
  >{tTool("common.settings.gpu.selftest", "label")}</button>
</fieldset>

<style>
  fieldset {
    display: grid;
    gap: var(--sp-2);
    justify-items: start;
    min-inline-size: 0;
    max-inline-size: 100%;
    border: 1px solid var(--border);
  }
  ul { margin: 0; padding-inline-start: var(--sp-5); }
  li + li { margin-block-start: var(--sp-2); }
  select, button { font: inherit; max-inline-size: 100%; }
</style>
