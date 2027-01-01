<script lang="ts">
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { t } from "../../i18n";
  import type { CapabilityReason, ParsingCapability } from "../../ipc/bindings";

  let {
    capability,
    reason = null,
    lowConfidence = false,
  }: {
    capability: ParsingCapability;
    reason?: CapabilityReason | null;
    lowConfidence?: boolean;
  } = $props();

  const capabilityKey = $derived(
    `common.mask.ai_capability_${capability}` as
      | "common.mask.ai_capability_full"
      | "common.mask.ai_capability_reduced"
      | "common.mask.ai_capability_basic"
      | "common.mask.ai_capability_none",
  );

  function openGuide(anchor: string) {
    window.dispatchEvent(
      new CustomEvent("help:open-guide", {
        detail: { sourceKey: "edit.mask.person_face_skin", anchor },
      }),
    );
  }
</script>

<div class="notice-stack">
  <div
    class="notice"
    role="status"
    data-capability={capability}
    data-reason={reason ?? undefined}
  >
    <p>{t(capabilityKey)}</p>
    {#if capability !== "full"}
      <button
        type="button"
        class="guide-link"
        data-help-key="edit.mask.person_face_skin"
        {@attach fromAction(help, (): HelpParams => "edit.mask.person_face_skin")}
        onclick={() => openGuide("05-mask-chinh-cuc-bo#che-do-co-ban")}
      >
        {t("common.mask.ai_capability_guide")}
      </button>
    {/if}
  </div>

  {#if lowConfidence}
    <div class="notice warning" role="status" data-low-confidence="true">
      <p>{t("common.mask.ai_low_confidence")}</p>
      <button
        type="button"
        class="guide-link"
        data-help-key="edit.mask.person_face_skin"
        {@attach fromAction(help, (): HelpParams => "edit.mask.person_face_skin")}
        onclick={() => openGuide("05-mask-chinh-cuc-bo#khi-mask-chua-chinh-xac")}
      >
        {t("common.mask.ai_low_confidence_guide")}
      </button>
    </div>
  {/if}
</div>

<style>
  .notice-stack {
    display: grid;
    gap: var(--sp-2, 8px);
  }
  .notice {
    padding: var(--sp-2, 8px);
    border: 1px solid var(--border, currentColor);
    border-radius: var(--r-sm, 4px);
    background: var(--bg-elevated, transparent);
    color: var(--text-primary, inherit);
  }
  .warning {
    border-width: 2px;
    border-style: dashed;
  }
  p {
    margin: 0;
  }
  .guide-link {
    margin-top: var(--sp-1, 4px);
    padding: var(--sp-1, 4px) var(--sp-2, 8px);
    color: inherit;
    background: transparent;
    border: 1px solid currentColor;
    border-radius: var(--r-sm, 4px);
    text-decoration: underline;
    cursor: pointer;
  }
  .guide-link:focus-visible {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
</style>
