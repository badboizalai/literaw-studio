<script lang="ts">
  import { onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { locale, t } from "../i18n";
  import type { MessageKey } from "../i18n/keys.gen";

  type ComponentGroup = "library" | "dll" | "data" | "font" | "model";

  interface ModelLicenses {
    code: string;
    weights: string;
    dataset: string;
  }

  interface NoticeComponent {
    name: string;
    version: string;
    group: ComponentGroup;
    spdx: string;
    copyright?: string;
    text_paths?: string[];
    source_url?: string;
    note_key?: "common.licenses.libraw_note";
    attribution?: string;
    model_id?: string;
    model_licenses?: ModelLicenses;
  }

  interface NoticesPayload {
    v: 1;
    app_version: string;
    generated: string;
    components: NoticeComponent[];
    licenses: Record<string, string>;
  }

  interface Props {
    onclose: () => void;
    baseUrl?: string;
  }

  const GROUP_ORDER: readonly ComponentGroup[] = ["library", "dll", "data", "font", "model"];
  const GROUP_KEYS: Record<ComponentGroup, MessageKey> = {
    library: "common.licenses.group_library",
    dll: "common.licenses.group_dll",
    data: "common.licenses.group_data",
    font: "common.licenses.group_font",
    model: "common.licenses.group_model",
  };

  let { onclose, baseUrl = "/licenses" }: Props = $props();

  let panel = $state<HTMLElement>();
  let notices = $state.raw<NoticesPayload | null>(null);
  let loadError = $state(false);
  let selected = $state.raw<NoticeComponent | null>(null);
  let licenseText = $state<string | null>(null);
  let textError = $state(false);
  let loadingText = $state(false);

  const textCache = new SvelteMap<string, string>();

  function isValidPayload(data: unknown): data is NoticesPayload {
    if (!data || typeof data !== "object") return false;
    const obj = data as Record<string, unknown>;
    return (
      obj.v === 1 &&
      typeof obj.app_version === "string" &&
      Array.isArray(obj.components) &&
      !!obj.licenses &&
      typeof obj.licenses === "object"
    );
  }

  function resolveTextPaths(comp: NoticeComponent, map: Record<string, string>): string[] {
    if (comp.text_paths && comp.text_paths.length > 0) return comp.text_paths;
    const direct = map[comp.spdx];
    if (direct) return [direct];
    const tokens = comp.spdx.split(/[\s()]+/).filter((tok) => tok && tok !== "AND" && tok !== "OR" && tok !== "WITH");
    const paths: string[] = [];
    for (const tok of tokens) {
      const hit = map[tok];
      if (hit && !paths.includes(hit)) paths.push(hit);
    }
    return paths;
  }

  const grouped = $derived.by(() => {
    void locale.current;
    if (!notices) return [];
    const buckets: Record<ComponentGroup, NoticeComponent[]> = {
      library: [],
      dll: [],
      data: [],
      font: [],
      model: [],
    };
    for (const comp of notices.components) {
      if (comp.group in buckets) buckets[comp.group].push(comp);
    }
    return GROUP_ORDER.filter((g) => buckets[g].length > 0).map((group) => ({
      group,
      label: t(GROUP_KEYS[group]),
      items: buckets[group],
    }));
  });

  onMount(() => {
    panel?.focus();
    let cancelled = false;
    void (async () => {
      try {
        const res = await fetch(`${baseUrl}/notices.json`);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const parsed: unknown = await res.json();
        if (!isValidPayload(parsed)) throw new Error("invalid notices payload");
        if (!cancelled) {
          notices = parsed;
          loadError = false;
        }
      } catch {
        if (!cancelled) loadError = true;
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  function selectComponent(comp: NoticeComponent) {
    selected = comp;
    licenseText = null;
    textError = false;
  }

  async function viewLicenseText() {
    if (!selected || !notices || loadingText) return;
    const paths = resolveTextPaths(selected, notices.licenses);
    if (paths.length === 0) {
      textError = true;
      return;
    }
    loadingText = true;
    textError = false;
    try {
      const parts: string[] = [];
      for (const rel of paths) {
        const url = `${baseUrl}/${rel}`;
        const cached = textCache.get(url);
        if (cached !== undefined) {
          parts.push(cached);
          continue;
        }
        const res = await fetch(url);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const body = await res.text();
        textCache.set(url, body);
        parts.push(body);
      }
      licenseText = parts.join("\n\n---\n\n");
    } catch {
      textError = true;
    } finally {
      loadingText = false;
    }
  }
</script>

<div
  class="licenses-dialog"
  data-licenses-dialog
  role="dialog"
  aria-modal="true"
  aria-labelledby="licenses-title"
  tabindex="-1"
  bind:this={panel}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    }
  }}
>
  <header>
    <h2 id="licenses-title">{(void locale.current, t("common.licenses.title"))}</h2>
    <button type="button" data-help-key="common.button.close" onclick={onclose}>
      {t("common.button.close")}
    </button>
  </header>

  {#if loadError}
    <p class="error" role="alert">{t("common.licenses.unavailable")}</p>
  {:else if notices && notices.components.length === 0}
    <p class="empty">{t("common.licenses.empty")}</p>
  {:else if notices}
    <div class="body">
      <div class="list" role="region" aria-labelledby="licenses-title">
        {#each grouped as section (section.group)}
          <section data-group={section.group}>
            <h3>{section.label}</h3>
            <ul>
              {#each section.items as item (`${item.group}:${item.name}@${item.version}`)}
                <li>
                  <button
                    type="button"
                    data-component={item.name}
                    data-help-key="common.licenses.license"
                    aria-pressed={selected === item}
                    onclick={() => selectComponent(item)}
                  >
                    <span class="name">{item.name}</span>
                    <span class="meta">{item.version} · {item.spdx}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>

      {#if selected}
        <article class="detail" aria-labelledby="license-detail-title">
          <h3 id="license-detail-title">{selected.name}</h3>
          <dl>
            <dt>{t("common.licenses.version")}</dt>
            <dd>{selected.version}</dd>
            <dt>{t("common.licenses.license")}</dt>
            <dd>{selected.spdx}</dd>
            {#if selected.copyright}
              <dt>{t("common.licenses.copyright")}</dt>
              <dd>{selected.copyright}</dd>
            {/if}
            {#if selected.source_url}
              <dt>{t("common.licenses.source")}</dt>
              <dd>{selected.source_url}</dd>
            {/if}
            {#if selected.attribution}
              <dt>{t("common.licenses.copyright")}</dt>
              <dd>{selected.attribution}</dd>
            {/if}
            {#if selected.model_licenses}
              <dt>{t("common.dialog.model_download.license_code")}</dt>
              <dd>{selected.model_licenses.code}</dd>
              <dt>{t("common.dialog.model_download.license_weights")}</dt>
              <dd>{selected.model_licenses.weights}</dd>
              <dt>{t("common.dialog.model_download.license_dataset")}</dt>
              <dd>{selected.model_licenses.dataset}</dd>
            {/if}
          </dl>

          {#if selected.note_key}
            <p class="note">{t(selected.note_key)}</p>
          {/if}

          <button
            type="button"
            data-view-license
            data-help-key="common.licenses.view_text"
            aria-disabled={loadingText}
            onclick={() => void viewLicenseText()}
          >
            {t("common.licenses.view_text")}
          </button>

          {#if textError}
            <p class="error" role="alert">{t("common.licenses.unavailable")}</p>
          {:else if licenseText !== null}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex (WCAG scrollable region) -->
            <section class="text-box" aria-labelledby="license-text-heading" tabindex="0">
              <h4 id="license-text-heading">{selected.spdx}</h4>
              <pre>{licenseText}</pre>
            </section>
          {/if}
        </article>
      {/if}
    </div>
  {/if}
</div>

<style>
  .licenses-dialog {
    position: absolute;
    inset: 0;
    z-index: 200;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    background: var(--bg-panel);
    color: var(--text-primary);
    padding: var(--sp-4);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    border-bottom: 1px solid var(--border);
    padding-bottom: var(--sp-2);
  }
  h2 {
    margin: 0;
    font-size: 1.1rem;
  }
  .body {
    display: grid;
    grid-template-columns: minmax(18rem, 1fr) minmax(20rem, 1.4fr);
    gap: var(--sp-4);
    min-height: 0;
    flex: 1;
  }
  .list,
  .detail {
    overflow: auto;
    min-height: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    text-align: left;
    padding: var(--sp-1) var(--sp-2);
    background: transparent;
    color: inherit;
    border: 1px solid transparent;
    border-bottom-color: var(--border);
  }
  li button[aria-pressed="true"] {
    background: var(--bg-elevated);
    border-color: var(--accent);
  }
  .meta {
    color: var(--text-secondary);
    font-size: 0.85rem;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-1) var(--sp-3);
  }
  dt {
    color: var(--text-secondary);
  }
  dd {
    margin: 0;
    word-break: break-word;
  }
  .note {
    padding: var(--sp-2);
    border-left: 3px solid var(--accent);
    background: var(--bg-elevated);
  }
  .text-box {
    margin-top: var(--sp-3);
    max-height: 24rem;
    overflow: auto;
    border: 1px solid var(--border);
    padding: var(--sp-2);
    background: var(--bg-elevated);
  }
  pre {
    margin: 0;
    white-space: pre-wrap;
    font-family: monospace;
    font-size: 0.85rem;
  }
  .error {
    color: var(--status-error, #e5534b);
  }
</style>
