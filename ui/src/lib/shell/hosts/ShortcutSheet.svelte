<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import "../theme/print.css";
  import { locale, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { fold } from "../../text/fold";

  interface Listed {
    scope: string;
    actionId: string;
    label: string;
    keys: string[];
  }
  interface Props {
    registry: { list: (locale: string) => Listed[] };
    onclose: () => void;
  }
  let { registry, onclose }: Props = $props();

  let query = $state("");

  // Đọc locale.current bên trong $derived để nhãn đổi ngay khi đổi ngôn ngữ.
  const groups = $derived.by(() => {
    const needle = fold(query.trim());
    const rows = registry.list(locale.current).filter((a) => fold(a.label).includes(needle));
    const byScope = new SvelteMap<string, Listed[]>();
    for (const row of rows) byScope.set(row.scope, [...(byScope.get(row.scope) ?? []), row]);
    return [...byScope].map(([scope, items]) => ({
      scope,
      title:
        scope === "global"
          ? t("common.shell.shortcuts_sheet.scope_global")
          : tTool(`common.nav.${scope}` as ToolKey, "label"),
      items,
    }));
  });
</script>

<div
  class="shortcut-sheet"
  role="dialog"
  aria-modal="true"
  aria-labelledby="shortcut-sheet-title"
  tabindex="-1"
  onkeydown={(e) => e.key === "Escape" && onclose()}
>
  <header>
    <h2 id="shortcut-sheet-title">{t("common.shell.shortcuts_sheet.title")}</h2>
    <input
      type="search"
      data-help-key="common.shell.shortcuts"
      bind:value={query}
      aria-label={t("common.shell.shortcuts_sheet.search")}
      placeholder={t("common.shell.shortcuts_sheet.search")}
    />
    <button
      type="button"
      class="no-print"
      data-help-key="common.shell.shortcuts"
      onclick={() => window.print()}>{t("common.shell.shortcuts_sheet.print")}</button
    >
    <button type="button" class="no-print" data-help-key="common.button.close" onclick={onclose}
      >{t("common.button.close")}</button
    >
  </header>
  {#each groups as group (group.scope)}
    <section>
      <h3>{group.title}</h3>
      <ul>
        {#each group.items as item (item.actionId)}
          <li data-action={item.actionId}><span>{item.label}</span> <kbd>{item.keys.join(" / ")}</kbd></li>
        {/each}
      </ul>
    </section>
  {/each}
</div>

<style>
  .shortcut-sheet {
    position: absolute;
    inset: 0;
    overflow: auto;
    background: var(--bg-panel);
    color: var(--text-primary);
    padding: var(--sp-4);
  }
  header {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-wrap: wrap;
  }
  h2 {
    margin-right: auto;
    font-size: 1.1rem;
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-1) 0;
    border-bottom: 1px solid var(--border);
  }
</style>
