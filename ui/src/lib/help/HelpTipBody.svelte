<script module lang="ts">
  import { createShortcutRegistry, DEFAULT_SHORTCUTS, type ShortcutSpec } from "../shell/registry/shortcuts";

  export type LiveShortcutRegistry = ReturnType<typeof createShortcutRegistry>;

  const mergeEffective = (registry: LiveShortcutRegistry): readonly ShortcutSpec[] => {
    const registered = registry.listActions();
    const ids = new Set(registered.map((a) => a.actionId));
    return [...registered, ...DEFAULT_SHORTCUTS.filter((d) => !ids.has(d.actionId))];
  };

  let liveRegistry = $state.raw<LiveShortcutRegistry | null>(null);
  let liveActions = $state.raw<readonly ShortcutSpec[]>(DEFAULT_SHORTCUTS);

  /** Live effective shortcuts table shared by menus, tabs, toggles, tooltips, and Settings. */
  export const effectiveShortcuts = {
    get registry() {
      return liveRegistry;
    },
    get actions() {
      return liveActions;
    },
  };

  export function bindShortcutRegistry(registry: LiveShortcutRegistry): () => void {
    liveRegistry = registry;
    liveActions = mergeEffective(registry);
    const stop = registry.onChange(() => {
      if (liveRegistry === registry) {
        liveActions = mergeEffective(registry);
      }
    });
    return () => {
      stop();
      if (liveRegistry === registry) {
        liveRegistry = null;
        liveActions = DEFAULT_SHORTCUTS;
      }
    };
  }
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { getHelpEntry, shortcutText } from "./content";
  import type { HelpOptions } from "./help.action";

  interface Props {
    options: HelpOptions;
    level: 1 | 2;
    disabled: boolean;
    onguide: () => void;
    /** Live table (`registry.listActions()`), so user overrides show. */
    actions?: readonly ShortcutSpec[];
  }
  let { options, level, disabled, onguide, actions }: Props = $props();

  const activeActions = $derived(actions ?? effectiveShortcuts.actions);
  const entry = $derived(getHelpEntry(options.key));
  const keys = $derived(shortcutText(options.key, activeActions) ?? (options.shortcut?.join("+") || undefined));
  const blocks = $derived.by(() => {
    const { long } = entry;
    if (long.unstructured) return [{ title: undefined, text: long.raw }];
    return [
      { title: t("common.tooltip.what"), text: long.what },
      { title: t("common.tooltip.when"), text: long.when },
      { title: t("common.tooltip.typical"), text: long.typical },
      { title: t("common.tooltip.pitfall"), text: long.pitfall },
    ].filter((b) => b.text);
  });

  // Plain text with **bold** and \n only; never {@html}. Odd parts of each line are bold.
  const rich = (text: string) => text.split("\n").map((line) => line.split(/\*\*(.+?)\*\*/));
</script>

<p><strong>{entry.label}</strong></p>
<p>{entry.short}</p>
{#if keys}
  <p>{t("common.tooltip.shortcut")}: <kbd>{keys}</kbd></p>
{/if}
{#if options.slider}
  <p class="hint">
    {t("common.tooltip.default_value", { value: options.slider.format(options.slider.defaultValue) })} · {t(
      "common.tooltip.double_click_reset",
    )}
  </p>
{/if}
{#if disabled && options.disabledReasonKey}
  <p>{t("common.tooltip.disabled_reason", { reason: t(options.disabledReasonKey) })}</p>
{/if}
{#if level === 2}
  {#each blocks as block, i (i)}
    {#if block.title}<h4>{block.title}</h4>{/if}
    {#each rich(block.text ?? "") as parts, line (line)}
      <p>
        {#each parts as part, j (j)}{#if j % 2}<strong>{part}</strong>{:else}{part}{/if}{/each}
      </p>
    {/each}
  {/each}
  <button type="button" data-help-key={options.key} onclick={onguide}>{t("common.tooltip.guide_link")}</button>
{:else}
  <p class="hint">{t("common.tooltip.more")}</p>
{/if}

<style>
  p {
    margin: 2px 0;
  }
  h4 {
    margin: 6px 0 0;
    font-size: inherit;
  }
  .hint {
    opacity: 0.8;
  }
</style>
