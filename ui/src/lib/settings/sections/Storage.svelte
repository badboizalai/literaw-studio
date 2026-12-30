<script lang="ts">
  import { onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { appDataDir, appLocalDataDir, dataDir, join, localDataDir, tempDir } from "@tauri-apps/api/path";
  import meta from "../../../../../locales/_meta.json";
  import { help } from "../../help/help.action";
  import { locale, t, tTool } from "../../i18n";
  import { formatBytes } from "../../i18n/format";
  import { commands, events, type CacheStat_Serialize, type ClearKind, type JobProgress,
    type MovableDir, type SettingsPatch } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import { settings, setSettings } from "../store.svelte";

  const mib = 1024 ** 2;
  const directories = ["cache", "models", "presets"] as const;
  const label = (dir: MovableDir) => `common.settings.paths.${dir}_dir` as const;
  const size = (bytes: number) => formatBytes(bytes, meta[locale.current as keyof typeof meta].intl);

  let stats = $state.raw<CacheStat_Serialize[]>([]);
  let defaults = $state<Partial<Record<MovableDir | "logs", string>>>({});
  let destinations = $state<Record<MovableDir, string>>({ cache: "", models: "", presets: "" });
  let error = $state<LiteRawError>();
  let invalid = $state<"thumbs" | "ai" | "history">();
  let scanned = $state(false);
  let busy = $state<"clear" | "move">();
  let jobId = $state<string>();
  let progress = $state.raw<JobProgress>();
  let freed = $state<number>();
  let moved = $state(false);
  let active = false;
  let revision = 0;
  let listening: Promise<unknown>;
  let receive: ((id: string, finish: () => void) => void) | undefined;

  function report(cause: unknown) {
    if (active) error = new LiteRawError(normalizeError(cause instanceof LiteRawError ? cause.ipc : cause));
  }

  async function refresh() {
    const request = ++revision;
    try {
      const result = await unwrap(commands.cacheStats());
      if (active && request === revision) stats = result;
    } catch (cause) {
      if (request === revision) report(cause);
    }
  }

  async function resolveDefaults() {
    const { os } = await unwrap(commands.appGetInfo());
    const windows = os === "windows";
    const local = windows ? await join(await localDataDir(), "LiteRAW") : await appLocalDataDir();
    const user = windows ? await join(await dataDir(), "LiteRAW") : await appDataDir();
    const logs = windows ? local : await join(await tempDir(), "LiteRAW");
    const result = {
      models: await join(local, "models"),
      presets: await join(user, "presets"),
      logs: await join(logs, "logs"),
    };
    if (active) defaults = result;
  }

  onMount(() => {
    active = true;
    const subscriptions = [
      events.jobDone.listen(({ payload }) => {
        if (payload.summary?.kind === "cache.scan") {
          scanned = true;
          void refresh();
        } else {
          receive?.(payload.jobId, () => {
            if (busy === "clear" && typeof payload.summary?.freedBytes === "number") {
              freed = payload.summary.freedBytes;
            }
            if (busy === "move") moved = true;
            scanned = false;
            void refresh();
          });
        }
      }),
      events.jobFailed.listen(({ payload }) => receive?.(payload.jobId, () => {
        error = new LiteRawError(payload.error);
      })),
      events.jobCancelled.listen(({ payload }) => receive?.(payload.jobId, () => {})),
      events.jobProgress.listen(({ payload }) => {
        if (payload.jobId === jobId) progress = payload;
      }),
    ];
    listening = Promise.all(subscriptions);
    void listening.then(refresh, report);
    void resolveDefaults().catch(report);
    return () => {
      active = false;
      receive = undefined;
      subscriptions.forEach((subscription) => void subscription.then((stop) => stop()).catch(report));
    };
  });

  async function run(kind: "clear" | "move", invoke: () => ReturnType<typeof commands.pathsMove>) {
    if (busy || !active) return;
    busy = kind;
    error = undefined;
    freed = undefined;
    moved = false;
    const early = new SvelteMap<string, () => void>();
    const finish = (update: () => void) => {
      update();
      busy = undefined;
      jobId = undefined;
      progress = undefined;
      receive = undefined;
    };
    try {
      await listening;
      if (!active) return;
      // A small job can finish before its IPC reply reaches the WebView.
      receive = (id, update) => {
        if (!jobId) early.set(id, update);
        else if (id === jobId) finish(update);
      };
      const id = await unwrap(invoke());
      if (!active) return;
      jobId = id;
      const update = early.get(id);
      if (update) finish(update);
      early.clear();
    } catch (cause) {
      finish(() => report(cause));
    }
  }

  async function clear(kind: ClearKind, key: "common.settings.cache.clear" | "common.settings.cache.clear_all") {
    if (await dialogs.confirm({
      titleKey: `${key}.label`,
      bodyKey: "common.settings.cache.clear_confirm",
      params: { name: kind === "all" ? t("common.settings.section.storage") : t(`common.settings.cache.${kind}`) },
      primaryKey: `${key}.label`,
      cancelKey: "common.button.cancel",
      danger: true,
    })) await run("clear", () => commands.appClearCache(kind));
  }

  async function move(dir: MovableDir) {
    const dest = destinations[dir].trim();
    if (dest && await dialogs.confirm({
      titleKey: "common.settings.paths.move_confirm_title",
      bodyKey: "common.settings.paths.move_confirm_body",
      params: { dest },
      primaryKey: `${label(dir)}.label`,
      cancelKey: "common.button.cancel",
    })) await run("move", () => commands.pathsMove(dir, dest, "move"));
  }

  async function save(patch: SettingsPatch) {
    invalid = undefined;
    error = undefined;
    try {
      await setSettings(patch);
      if (patch.cache && active) void refresh();
    } catch (cause) {
      report(cause);
    }
  }

  const limits = [
    { id: "thumbs", key: "common.settings.cache.thumbs_limit", min: 1, max: 50, step: "any",
      value: () => settings.value?.cache.thumbs_max_gb ?? 2,
      patch: (value: number) => ({ cache: { thumbs_max_gb: value } }) },
    { id: "ai", key: "common.settings.cache.ai_limit", min: 0.5, max: 20, step: "any",
      value: () => (settings.value?.cache.ai_max_mb ?? 2048) / 1024,
      patch: (value: number) => ({ cache: { ai_max_mb: Math.round(value * 1024) } }) },
    { id: "history", key: "common.settings.history_persist", min: 0, max: 200, step: "1",
      value: () => settings.value?.sidecar.history_persist ?? 50,
      patch: (value: number) => ({ sidecar: { history_persist: value } }) },
  ] as const;

  async function change(input: HTMLInputElement, limit: (typeof limits)[number]) {
    const value = input.valueAsNumber;
    if (!input.validity.valid || !Number.isFinite(value)) {
      error = undefined;
      invalid = limit.id;
    } else {
      await save(limit.patch(value));
    }
    input.value = String(limit.value());
  }

  async function reset() {
    if (await dialogs.confirm({
      titleKey: "common.settings.section.storage",
      bodyKey: "common.settings.reset_confirm",
      primaryKey: "common.settings.reset_section.label",
      cancelKey: "common.button.cancel",
      danger: true,
    })) await save({ cache: { thumbs_max_gb: 2, ai_max_mb: 2048 }, sidecar: { history_persist: 50 } });
  }
</script>

{#snippet limitField(limit: (typeof limits)[number])}
  <label>
    {tTool(limit.key, "label")}
    <input type="number" min={limit.min} max={limit.max} step={limit.step} required
      value={limit.value()} disabled={!settings.value} data-help-key={limit.key}
      aria-invalid={invalid === limit.id ? true : undefined}
      {@attach (node) => help(node, limit.key).destroy}
      onchange={({ currentTarget }) => change(currentTarget, limit)} />
  </label>
{/snippet}

<div class="controls">
  {#if stats.length && !scanned}<small>{t("common.settings.cache.estimate")}</small>{/if}
  {#each stats as stat (stat.kind)}
    <div>
      <strong>{t(`common.settings.cache.${stat.kind}`)}</strong>
      <div>
        {t("common.settings.cache.usage", { size: size(stat.usedMb * mib) })}
        {#if stat.limitMb != null}
          · {t("common.settings.cache.limit", { size: size(stat.limitMb * mib) })}
        {/if}
        · {t("common.settings.cache.items", { count: stat.items })}
      </div>
      <div>{stat.dir}</div>
      <button type="button" disabled={!!busy} data-help-key="common.settings.cache.clear"
        {@attach (node) => help(node, "common.settings.cache.clear").destroy}
        onclick={() => clear(stat.kind, "common.settings.cache.clear")}
      >{tTool("common.settings.cache.clear", "label")}</button>
    </div>
  {/each}
  <button type="button" disabled={!!busy || !stats.length} data-help-key="common.settings.cache.clear_all"
    {@attach (node) => help(node, "common.settings.cache.clear_all").destroy}
    onclick={() => clear("all", "common.settings.cache.clear_all")}
  >{tTool("common.settings.cache.clear_all", "label")}</button>

  {@render limitField(limits[0])}
  {@render limitField(limits[1])}

  {#each directories as dir (dir)}
    <div>
      <label>
        {tTool(label(dir), "label")}
        <span>{settings.value?.paths[`${dir}_dir`] ?? defaults[dir] ??
          (dir === "cache" ? stats.find((stat) => stat.kind === "thumbs")?.dir : undefined) ??
          t("common.settings.paths.default_location")}</span>
        <input type="text" bind:value={destinations[dir]} disabled={!!busy || !settings.value}
          aria-label={tTool(label(dir), "label")} data-help-key={label(dir)}
          {@attach (node) => help(node, label(dir)).destroy} />
      </label>
      <button type="button" disabled={!!busy || !settings.value || !destinations[dir].trim()}
        data-help-key={label(dir)} {@attach (node) => help(node, label(dir)).destroy}
        onclick={() => move(dir)}
      >{t("common.settings.paths.move_action", { folder: tTool(label(dir), "label") })}</button>
    </div>
  {/each}

  <div data-help-key="common.settings.paths.logs_dir" {@attach (node) => help(node, "common.settings.paths.logs_dir").destroy}>
    <strong>{tTool("common.settings.paths.logs_dir", "label")}</strong>
    <div>{settings.value?.paths.logs_dir ?? defaults.logs ?? t("common.settings.paths.default_location")}</div>
  </div>
  <div>
    <strong>{t("common.settings.sidecar.kind_label")}</strong>
    <div><code>{t("common.settings.sidecar.kind")}</code></div>
    <small>{t("common.settings.sidecar.explain")}</small>
  </div>

  {@render limitField(limits[2])}
  <button type="button" disabled={!settings.value || !!busy} data-help-key="common.settings.reset_section"
    {@attach (node) => help(node, "common.settings.reset_section").destroy} onclick={reset}
  >{tTool("common.settings.reset_section", "label")}</button>

  {#if busy === "move"}
    <div>
      <progress aria-label={t("common.settings.paths.moving")}
        max={progress?.total || 1} value={progress?.total ? progress.done : undefined}></progress>
      <button type="button" disabled={!jobId} data-help-key="common.settings.paths.cancel_move"
        {@attach (node) => help(node, "common.settings.paths.cancel_move").destroy}
        onclick={() => jobId && void unwrap(commands.jobCancel(jobId)).catch(report)}
      >{tTool("common.settings.paths.cancel_move", "label")}</button>
    </div>
  {:else if busy === "clear"}
    <p role="status">{t("common.settings.cache.clearing")}</p>
  {/if}
  {#if moved}<p role="status">{t("common.settings.paths.moved")}</p>{/if}
  {#if freed !== undefined}<p role="status">{t("common.settings.cache.freed", { size: size(freed) })}</p>{/if}
  {#if error}<p role="alert">{error.toMessage(t)}</p>{/if}
  {#if invalid}
    <p role="alert">{t(invalid === "history" ? "common.settings.sidecar.history_range" : `common.settings.cache.${invalid}_range`)}</p>
  {/if}
</div>

<style>
  .controls { display: grid; gap: var(--sp-4); justify-items: start; }
  label { display: grid; gap: var(--sp-1); }
  div { min-width: 0; max-width: 100%; overflow-wrap: anywhere; }
  input, button { font: inherit; max-width: 100%; }
</style>
