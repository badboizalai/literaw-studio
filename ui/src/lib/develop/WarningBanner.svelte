<!-- Develop warning banner CMP-11 (SPEC-U03 REQ-U03-33, AC-U03-23): non-blocking, max 1 visible (latest wins). -->
<script module lang="ts">
  import { tTool } from "../i18n";
  import type { ToolKey } from "../i18n/keys.gen";
  import { SvelteSet } from "svelte/reactivity";

  export type DevelopWarningId = "highlights_clipped" | "shadows_clipped" | "preset_strong";

  export interface DevelopWarningInput {
    id: DevelopWarningId;
    anchor?: string;
    sourceKey?: ToolKey;
  }

  interface ActiveWarning {
    id: DevelopWarningId;
    anchor: string;
    sourceKey: ToolKey;
  }

  const DEFAULT_SOURCE: Record<DevelopWarningId, ToolKey> = {
    highlights_clipped: "view.clipping.warning",
    shadows_clipped: "view.clipping.warning",
    preset_strong: "preset.card.amount",
  };

  const isWarningId = (value: unknown): value is DevelopWarningId =>
    value === "highlights_clipped" || value === "shadows_clipped" || value === "preset_strong";

  // Module-level session state: dismissed warnings stay hidden for the session.
  const dismissed = new SvelteSet<DevelopWarningId>();
  let current = $state.raw<ActiveWarning | null>(null);

  export const developWarnings = {
    show(input: DevelopWarningId | DevelopWarningInput): void {
      const id = typeof input === "string" ? input : input.id;
      if (!isWarningId(id) || dismissed.has(id)) return;
      const sourceKey = typeof input === "string" ? DEFAULT_SOURCE[id] : (input.sourceKey ?? DEFAULT_SOURCE[id]);
      const anchor = (typeof input === "string" ? undefined : input.anchor) ?? tTool(sourceKey, "guide_anchor");
      current = { id, anchor, sourceKey };
    },
    dismiss(): void {
      if (!current) return;
      dismissed.add(current.id);
      current = null;
    },
    reset(): void {
      dismissed.clear();
      current = null;
    },
  };
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../i18n";
  import { help } from "../help/help.action";

  onMount(() => {
    const onWarning = (event: Event) => {
      const detail = (event as CustomEvent<DevelopWarningId | DevelopWarningInput>).detail;
      if (detail) developWarnings.show(detail);
    };
    window.addEventListener("develop:warning", onWarning);
    return () => window.removeEventListener("develop:warning", onWarning);
  });

  function openGuide() {
    if (!current) return;
    const detail = { anchor: current.anchor, sourceKey: current.sourceKey };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  }
</script>

{#if current}
  <div class="banner" role="status" aria-live="polite" data-warning={current.id}>
    <span class="icon" aria-hidden="true">⚠</span>
    <span class="message">{t(`common.warning.${current.id}`)}</span>
    <div class="actions">
      <button type="button" data-help-key={current.sourceKey} use:help={current.sourceKey} onclick={openGuide}
        >{t("common.button.learn_more")}</button
      >
      <button type="button" data-help-key={current.sourceKey} use:help={current.sourceKey} onclick={() => developWarnings.dismiss()}
        >{t("common.button.skip")}</button
      >
    </div>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    margin-block: var(--sp-2);
    background: var(--bg-elevated);
    border: 1px solid var(--warning);
    border-radius: var(--r-md);
  }
  .icon {
    color: var(--warning);
    flex-shrink: 0;
  }
  .message {
    flex: 1 1 10rem;
    min-width: 0;
  }
  .actions {
    display: flex;
    gap: var(--sp-1);
    flex-shrink: 0;
  }
</style>
