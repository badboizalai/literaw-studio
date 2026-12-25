<script lang="ts">
  import { t } from "../../i18n";

  interface Props {
    onopen: () => void;
    ondismiss: () => void;
  }
  let { onopen, ondismiss }: Props = $props();
</script>

<div class="banner" role="region" aria-label={t("common.onboarding.quick_setup_banner")}>
  <button type="button" class="open" data-help-key="common.onboarding.next" onclick={onopen}>
    {t("common.onboarding.quick_setup_banner")}
  </button>
  <button type="button" data-help-key="common.button.close" onclick={ondismiss}>
    {t("common.button.close")}
  </button>
</div>

<style>
  .banner {
    position: fixed;
    right: var(--sp-4);
    bottom: var(--sp-4);
    z-index: 60;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    background: var(--bg-elevated);
    border: 1px solid var(--accent);
    border-radius: var(--r-md);
  }
  .open {
    font-weight: 600;
  }
</style>
