<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { GpuCheckResult } from "../types";

  interface Props {
    result: GpuCheckResult | undefined;
    running: boolean;
    safeMode: boolean;
    onrecheck: () => void;
  }
  let { result, running, safeMode, onrecheck }: Props = $props();

  const needsAdvice = $derived(result?.verdict === "slow" || result?.verdict === "cpu");

  function openFaq() {
    window.dispatchEvent(
      new CustomEvent("help:open-guide", {
        detail: { anchor: "12-cau-hoi-thuong-gap#faq-loi", sourceKey: "common.onboarding.gpu_recheck" },
      }),
    );
  }
</script>

<div class="gpu-box" aria-live="polite" aria-busy={running}>
  {#if running && !result}
    <p>{t("common.onboarding.gpu_running")}</p>
  {:else if result?.verdict === "ready"}
    <p class="status ready">{t("common.onboarding.gpu_ok")}</p>
  {:else if result?.verdict === "slow"}
    <p class="status slow">{t("common.onboarding.gpu_slow")}</p>
  {:else if result?.verdict === "cpu"}
    <p class="status cpu">{t("common.onboarding.gpu_cpu")}</p>
  {:else}
    <p class="status unknown">{t("common.onboarding.gpu_unknown")}</p>
  {/if}

  {#if result?.adapterName}
    <p class="adapter">{result.adapterName}</p>
  {/if}

  {#if result && result.ai !== "unknown"}
    <p class="ai">
      {t(result.ai === "directml" ? "common.onboarding.ai_directml" : "common.onboarding.ai_cpu")}
    </p>
  {/if}

  {#if needsAdvice}
    <ul class="advice">
      <li>{t("common.onboarding.gpu_advice_driver")}</li>
      <li>{t("common.onboarding.gpu_advice_power")}</li>
    </ul>
    <button
      type="button"
      class="link"
      data-wizard-local
      data-help-key="common.button.learn_more"
      onclick={openFaq}>{t("common.button.learn_more")}</button
    >
  {/if}
</div>

<div class="recheck">
  <button
    type="button"
    data-wizard-local
    data-help-key="common.onboarding.gpu_recheck"
    use:help={"common.onboarding.gpu_recheck"}
    disabled={running || safeMode}
    onclick={onrecheck}>{tTool("common.onboarding.gpu_recheck", "label")}</button
  >
</div>

<style>
  .gpu-box {
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--bg-panel);
  }
  .status {
    margin: 0 0 var(--sp-2);
    font-weight: 600;
  }
  .adapter,
  .ai {
    margin: var(--sp-1) 0;
    color: var(--text-muted);
    font-size: var(--fs-sm);
  }
  .advice {
    margin: var(--sp-2) 0;
    padding-left: var(--sp-4);
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }
  .recheck {
    margin-top: var(--sp-3);
  }
</style>
