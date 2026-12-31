<script lang="ts">
  import type { Snippet } from "svelte";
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
    modeSwitch?: Snippet;
  }
  let { modules, active, visited, actions, onselect, onguide, onsettings, modeSwitch }: Props = $props();
</script>

<div class="topbar">
  <MenuBar {actions} />
  <ModuleTabs {modules} {active} {visited} {onselect} />
  {@render modeSwitch?.()}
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
  /* AppShell's header track must grow with the wrapped controls. */
  :global(.shell:has(> header > .topbar)) {
    grid-template-rows: minmax(3rem, auto) minmax(0, 1fr) var(--film-h, 6rem) 1.5rem;
  }
  .topbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 1rem;
    min-height: calc(3rem - 1px);
    padding: 0 0.5rem;
  }
  .topbar > :global([role="menubar"]),
  .topbar > :global([role="tablist"]),
  .end,
  .end > :global([role="group"]) {
    flex-wrap: wrap;
    min-width: 0;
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
    overflow-wrap: anywhere;
  }
</style>
