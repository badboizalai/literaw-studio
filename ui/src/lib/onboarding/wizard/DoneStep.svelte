<script lang="ts">
  import { t } from "../../i18n";

  interface Props {
    hasSamples: boolean;
    onstarttour?: () => void;
    onclose: () => void;
  }
  let { hasSamples, onstarttour, onclose }: Props = $props();
</script>

<div class="done">
  <p>{t("common.onboarding.done_title")}</p>
  <div class="actions">
    {#if hasSamples}
      <button
        type="button"
        class="primary"
        data-help-key="common.onboarding.next"
        onclick={() => onstarttour?.()}
      >{t("common.onboarding.tour_start")}</button>
    {/if}
    <button
      type="button"
      data-help-key="common.button.done"
      onclick={onclose}
    >{t("common.onboarding.tour_skip")}</button>
  </div>
</div>

<style>
  .done {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
    justify-content: flex-end;
  }
  .primary {
    background: var(--accent);
    color: var(--text-on-accent, #fff);
  }
</style>
