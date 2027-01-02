<!-- XMP import report dialog (SPEC-L02 §6, REQ-L02-15, REQ-L02-24). Dynamically imported. -->
<script lang="ts">
  import { has, t } from "../i18n";
  import type { BatchImportResult_Serialize, ImportReport_Serialize, ReportField_Serialize } from "../ipc/bindings";

  type TabId = "mapped" | "approximated" | "unsupported" | "other";
  type OtherRow = { kind: "unknown" | "clamped" | "invalid" | "info"; field: ReportField_Serialize };

  let {
    report,
    batch,
    fileName,
    onclose,
  }: {
    report?: ImportReport_Serialize;
    batch?: BatchImportResult_Serialize;
    fileName?: string;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  let panel: HTMLDialogElement;
  let activeTab = $state<TabId>("mapped");
  let selectedIndex = $state(0);
  let copied = $state(false);

  const tabs: { id: TabId; labelKey: string }[] = [
    { id: "mapped", labelKey: "common.xmp_import.report.mapped" },
    { id: "approximated", labelKey: "common.xmp_import.report.approximated" },
    { id: "unsupported", labelKey: "common.xmp_import.report.unsupported" },
    { id: "other", labelKey: "common.xmp_import.report.other" },
  ];

  const selectedItem = $derived(batch?.items[selectedIndex] ?? batch?.items[0]);
  const activeReport = $derived<ImportReport_Serialize | null>(report ?? selectedItem?.report ?? null);

  const otherRows = $derived.by<OtherRow[]>(() => {
    if (!activeReport) return [];
    return [
      ...activeReport.unknown.map((field) => ({ kind: "unknown" as const, field })),
      ...activeReport.clamped.map((field) => ({ kind: "clamped" as const, field })),
      ...activeReport.invalid.map((field) => ({ kind: "invalid" as const, field })),
      ...activeReport.info.map((field) => ({ kind: "info" as const, field })),
    ];
  });

  const activeFields = $derived.by<ReportField_Serialize[]>(() => {
    if (!activeReport || activeTab === "other") return [];
    return activeReport[activeTab];
  });

  function pct(value: number | null | undefined) {
    return value == null ? 0 : Math.round(value * 100);
  }

  function labelFor(key: string | null | undefined) {
    return key && has(key) ? t(key) : "";
  }

  function tabCount(id: TabId) {
    if (!activeReport) return 0;
    if (id === "other") return otherRows.length;
    return activeReport[id].length;
  }

  $effect(() => {
    if (panel && !panel.open) panel.showModal();
  });

  function onTabKeydown(event: KeyboardEvent) {
    const idx = tabs.findIndex((tab) => tab.id === activeTab);
    let next: number;
    if (event.key === "ArrowRight") next = (idx + 1) % tabs.length;
    else if (event.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = tabs.length - 1;
    else return;
    event.preventDefault();
    activeTab = tabs[next].id;
    const buttons = panel.querySelectorAll<HTMLButtonElement>('[role="tab"]');
    buttons[next]?.focus();
  }

  function formatReport(rep: ImportReport_Serialize, name?: string) {
    const lines: string[] = [];
    if (name) lines.push(name);
    lines.push(
      t("common.xmp_import.report.summary", {
        mapped: rep.mapped.length,
        approximated: rep.approximated.length,
        unsupported: rep.unsupported.length,
        coverage: pct(rep.coverage),
      }),
    );
    const sections: [string, ReportField_Serialize[]][] = [
      [t("common.xmp_import.report.mapped"), rep.mapped],
      [t("common.xmp_import.report.approximated"), rep.approximated],
      [t("common.xmp_import.report.unsupported"), rep.unsupported],
      [t("common.xmp_import.report.unknown"), rep.unknown],
      [t("common.xmp_import.report.clamped"), rep.clamped],
      [t("common.xmp_import.report.invalid"), rep.invalid],
      [t("common.xmp_import.report.info"), rep.info],
    ];
    for (const [heading, list] of sections) {
      if (!list.length) continue;
      lines.push(`${heading} (${list.length}):`);
      for (const f of list) {
        // Never include file paths or arbitrary user values in clipboard text.
        const group = labelFor(f.groupKey);
        const note = labelFor(f.noteKey);
        lines.push(`- ${f.crs}${group ? ` [${group}]` : ""}${note ? ` — ${note}` : ""}`);
      }
    }
    return lines.join("\n");
  }

  async function copyReport() {
    const parts: string[] = [];
    if (batch) {
      parts.push(
        t("common.xmp_import.report.batch_summary", {
          ok: batch.summary.ok,
          duplicates: batch.summary.duplicates,
          failed: batch.summary.failed,
          coverage: pct(batch.summary.meanCoverage),
        }),
      );
      for (const item of batch.items) {
        if (item.report) parts.push(formatReport(item.report, item.fileName));
        else parts.push(`${item.fileName}: ${labelFor(item.errorKey) || item.status}`);
      }
    } else if (activeReport) {
      parts.push(formatReport(activeReport, fileName));
    }
    if (!parts.length) return;
    await navigator.clipboard?.writeText(parts.join("\n\n"));
    copied = true;
  }
</script>

<dialog
  bind:this={panel}
  aria-labelledby={`${uid}-title`}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <header>
    <h2 id={`${uid}-title`}>{t("common.xmp_import.report.title")}</h2>
    {#if batch}
      <p class="summary">
        {t("common.xmp_import.report.batch_summary", {
          ok: batch.summary.ok,
          duplicates: batch.summary.duplicates,
          failed: batch.summary.failed,
          coverage: pct(batch.summary.meanCoverage),
        })}
      </p>
    {:else if activeReport}
      <p class="summary">
        {t("common.xmp_import.report.summary", {
          mapped: activeReport.mapped.length,
          approximated: activeReport.approximated.length,
          unsupported: activeReport.unsupported.length,
          coverage: pct(activeReport.coverage),
        })}
      </p>
    {/if}
  </header>

  {#if batch && batch.items.length}
    <ul class="batch-items">
      {#each batch.items as item, idx (item.fileName + idx)}
        <li>
          <button
            type="button"
            data-help-key="preset.import.xmp"
            class:selected={idx === selectedIndex}
            onclick={() => (selectedIndex = idx)}
          >
            <span>{item.fileName}</span>
            {#if item.errorKey && has(item.errorKey)}
              <small>{t(item.errorKey)}</small>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="tabs-wrap">
    <div role="tablist" aria-label={t("common.xmp_import.report.title")}>
      {#each tabs as tab (tab.id)}
        <button
          type="button"
          data-help-key="preset.import.xmp"
          role="tab"
          id={`${uid}-tab-${tab.id}`}
          aria-selected={activeTab === tab.id}
          aria-controls={`${uid}-panel`}
          tabindex={activeTab === tab.id ? 0 : -1}
          onclick={() => (activeTab = tab.id)}
          onkeydown={onTabKeydown}
        >
          {t(tab.labelKey)}
        </button>
      {/each}
    </div>

    <div
      role="tabpanel"
      id={`${uid}-panel`}
      aria-labelledby={`${uid}-tab-${activeTab}`}
      class="panel"
    >
      {#if !activeReport || tabCount(activeTab) === 0}
        <p class="empty">{t("common.xmp_import.report.empty")}</p>
      {:else if activeTab === "other"}
        <ul class="fields">
          {#each otherRows as row, i (row.field.crs + i)}
            <li>
              <span class="group">{labelFor(row.field.groupKey)}</span>
              <span class="kind">{t(`common.xmp_import.report.${row.kind}`)}</span>
              <code>{row.field.crs}</code>
              <span class="val">{row.field.value}</span>
              {#if row.field.noteKey && has(row.field.noteKey)}
                <small>{t(row.field.noteKey)}</small>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <ul class="fields">
          {#each activeFields as field, i (field.crs + i)}
            <li>
              <span class="group">{labelFor(field.groupKey)}</span>
              <code>{field.crs}</code>
              <span class="val">{field.value}</span>
              {#if field.noteKey && has(field.noteKey)}
                <small>{t(field.noteKey)}</small>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>

  <footer>
    <button type="button" data-help-key="preset.import.xmp" onclick={() => void copyReport()}>
      {t(copied ? "common.xmp_import.report.copied" : "common.xmp_import.report.copy")}
    </button>
    <button type="button" data-help-key="preset.import.xmp" onclick={onclose}>{t("common.button.close")}</button>
  </footer>
</dialog>

<style>
  dialog {
    max-width: 40rem;
    width: min(92vw, 40rem);
    padding: var(--sp-4);
    background: var(--bg-elevated);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin: 0 0 var(--sp-1);
    font-size: var(--fs-lg);
  }
  .summary {
    margin: 0 0 var(--sp-3);
    font-size: var(--fs-sm);
  }
  .batch-items,
  .fields {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 14rem;
    overflow: auto;
    display: grid;
    gap: var(--sp-1);
  }
  [role="tablist"] {
    display: flex;
    gap: var(--sp-2);
    border-bottom: 1px solid var(--border);
    margin: var(--sp-2) 0;
  }
  [role="tab"][aria-selected="true"] {
    border-bottom: 2px solid var(--accent);
    font-weight: 600;
  }
  .fields li {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    align-items: baseline;
    font-size: var(--fs-sm);
  }
  code {
    font-family: var(--font-mono, monospace);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }
</style>
