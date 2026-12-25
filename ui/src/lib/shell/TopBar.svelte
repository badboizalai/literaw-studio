<script lang="ts">
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import LangToggle from "./LangToggle.svelte";
  import MenuBar from "./MenuBar.svelte";
  import ModuleTabs from "./ModuleTabs.svelte";
  import type { ModuleId } from "./registry/panels";
  import type { ShortcutAction } from "./registry/shortcuts";

  interface Props {
    modules: readonly ModuleId[];
    active: ModuleId;
    visited: ReadonlySet<ModuleId>;
    actions: ShortcutAction[];
    onselect: (module: ModuleId) => void;
    onguide: () => void;
    onsettings: () => void;
  }
  let { modules, active, visited, actions, onselect, onguide, onsettings }: Props = $props();
</script>

<div class="topbar">
  <MenuBar {actions} />
  <ModuleTabs {modules} {active} {visited} {onselect} />
  <div class="end">
    <LangToggle />
    <button
      type="button"
      data-settings
      aria-label={tTool("common.shell.settings", "label")}
      data-help-key="common.shell.settings"
      use:help={"common.shell.settings"}
      onclick={onsettings}>⚙</button
    >
    <button type="button" data-guide data-help-key="common.shell.help" use:help={"common.shell.help"} onclick={onguide}
      >{tTool("common.shell.help", "label")}</button
    >
  </div>
</div>

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: 1rem;
    height: 100%;
    padding: 0 0.5rem;
    white-space: nowrap;
  }
  .end {
    display: flex;
    gap: 0.5rem;
    margin-left: auto;
  }
  .topbar :global(button) {
    padding: 0.35rem 0.6rem;
    border: 0;
    background: none;
    color: var(--text-primary);
    font: inherit;
  }
</style>
