<script lang="ts">
  import { onMount } from "svelte";
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { t } from "../../i18n";

  // REQ-R05-11: xác nhận trước khi đồng bộ / nguồn ngoài chỉnh tay đổi khuôn mặt.
  let { images, faces, level, onconfirm, oncancel }: {
    images: number;
    faces: number;
    /** Largest absolute slider value being applied, 0..100. */
    level: number;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();

  const titleId = $props.id();
  const KEY = "retouch.liquify.reset_face";
  let cancel = $state<HTMLButtonElement>();
  onMount(() => cancel?.focus());
</script>

<div role="dialog" aria-modal="true" aria-labelledby={titleId} tabindex="-1"
  onkeydown={(event) => { if (event.key === "Escape") { event.stopPropagation(); oncancel(); } }}>
  <h2 id={titleId}>{t("common.liquify.confirm_apply_title")}</h2>
  <p>{t("common.liquify.confirm_apply_body", { images, faces, level })}</p>
  <button bind:this={cancel} type="button" data-help-key={KEY} {@attach fromAction(help, (): HelpParams => KEY)} onclick={oncancel}>
    {t("common.liquify.confirm_apply_no")}
  </button>
  <button type="button" data-help-key={KEY} {@attach fromAction(help, (): HelpParams => KEY)} onclick={onconfirm}>
    {t("common.liquify.confirm_apply_yes")}
  </button>
</div>

<style>
  div {
    position: fixed;
    inset: 30% 0 auto;
    z-index: 90;
    width: min(28rem, 90vw);
    margin-inline: auto;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--bg-elevated);
    color: var(--text-primary);
  }
</style>
