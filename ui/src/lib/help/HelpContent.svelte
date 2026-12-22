<script lang="ts">
  import { t, tTool } from "../i18n";
  import type { HelpOptions } from "./help.action";

  interface Props {
    options: HelpOptions;
    level: 1 | 2;
    disabled: boolean;
    onguide: () => void;
  }
  let { options, level, disabled, onguide }: Props = $props();

  // Plain text with **bold** and \n only; never {@html}. Odd parts of each line are bold.
  const rich = (text: string) => text.split("\n").map((line) => line.split(/\*\*(.+?)\*\*/));
</script>

<div class="box" class:long={level === 2}>
  <span class="arrow" data-arrow></span>
  <p class="title">
    {tTool(options.key, "label")}
    {#if options.shortcut?.length}<kbd>{options.shortcut.join("+")}</kbd>{/if}
  </p>
  <p>{tTool(options.key, "tooltip_short")}</p>
  {#if disabled && options.disabledReasonKey}
    <p>{t("common.tooltip.disabled_reason", { reason: t(options.disabledReasonKey) })}</p>
  {/if}
  {#if options.slider}
    <p class="hint">{t("common.tooltip.double_click_reset")}: {options.slider.format(options.slider.defaultValue)}</p>
  {/if}
  {#if level === 2}
    {#each rich(tTool(options.key, "tooltip_long")) as parts, line (line)}
      <p>
        {#each parts as part, i (i)}{#if i % 2}<strong>{part}</strong>{:else}{part}{/if}{/each}
      </p>
    {/each}
    <button type="button" data-help-key={options.key} onclick={onguide}>{t("common.tooltip.guide_link")}</button>
  {:else}
    <p class="hint">{t("common.tooltip.more")}</p>
  {/if}
</div>

<style>
  .box {
    max-width: 280px;
    padding: 8px 12px;
    border: 1px solid var(--border, #555);
    border-radius: 6px;
    background: var(--bg-elevated, #2a2a2a);
    color: var(--text-primary, #f2f2f2);
    font-size: 13px;
    line-height: 1.4;
  }
  .long {
    max-width: 360px;
  }
  .arrow {
    position: absolute;
    width: 8px;
    height: 8px;
    background: inherit;
    transform: rotate(45deg);
  }
  p {
    margin: 2px 0;
  }
  .title {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-weight: 600;
  }
  .hint {
    opacity: 0.8;
  }
  @media (prefers-reduced-motion: no-preference) {
    .box {
      animation: fade 120ms ease-out;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
