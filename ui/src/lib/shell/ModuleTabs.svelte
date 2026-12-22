<script module lang="ts">
  /** "Ctrl+Alt+Digit1" -> ["Ctrl", "Alt", "1"], as shown in menus and tooltips. */
  export const keyParts = (combo: string) => combo.split("+").map((part) => part.replace(/^(Key|Digit)/, ""));
</script>

<script lang="ts">
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import type { ModuleId } from "./registry/panels";
  import { DEFAULT_SHORTCUTS } from "./registry/shortcuts";

  interface Props {
    modules: readonly ModuleId[];
    active: ModuleId;
    visited: ReadonlySet<ModuleId>;
    onselect: (module: ModuleId) => void;
  }
  let { modules, active, visited, onselect }: Props = $props();

  const shortcut = (module: ModuleId) =>
    keyParts(DEFAULT_SHORTCUTS.find((a) => a.actionId === `shell.module_${module}`)!.keys[0]);

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const at = modules.indexOf(active);
    const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: -1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    const module = modules.at(to % modules.length)!;
    onselect(module);
    event.currentTarget.parentElement?.querySelector<HTMLElement>(`#tab-${module}`)?.focus();
  }
</script>

<div role="tablist">
  {#each modules as module (module)}
    <button
      type="button"
      role="tab"
      id="tab-{module}"
      aria-selected={module === active}
      aria-controls={visited.has(module) ? `module-${module}` : undefined}
      tabindex={module === active ? 0 : -1}
      data-help-key="common.nav.{module}"
      use:help={{ key: `common.nav.${module}`, shortcut: shortcut(module) }}
      onclick={() => onselect(module)}
      {onkeydown}>{tTool(`common.nav.${module}`, "label")}</button
    >
  {/each}
</div>

<style>
  [role="tablist"] {
    display: flex;
  }
  [aria-selected="true"] {
    box-shadow: inset 0 -2px var(--accent);
  }
</style>
