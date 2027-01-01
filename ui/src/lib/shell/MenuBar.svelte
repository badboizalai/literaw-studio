<script lang="ts">
  import { tick } from "svelte";
  import { help, helpController } from "../help/help.action";
  import { effectiveShortcuts } from "../help/HelpTipBody.svelte";
  import { t } from "../i18n";
  import { keyParts } from "./ModuleTabs.svelte";
  import type { ShortcutAction } from "./registry/shortcuts";

  let { actions }: { actions: ShortcutAction[] } = $props();

  // item -> actionId; an item stays disabled until an action with that id is passed in.
  const MENUS: Record<string, Record<string, string>> = {
    file: { open: "", open_folder: "", import: "", save_sidecar: "", export: "file.export", settings: "settings.open", quit: "" },
    edit: {
      undo: "edit.undo",
      redo: "edit.redo",
      copy_settings: "edit.copy_settings",
      paste_settings: "edit.paste_settings",
      sync: "edit.sync",
      reset_all: "edit.reset_all",
    },
    view: { before_after: "view.before_after", full_screen: "", panels: "shell.toggle_panels", theme: "" },
    help: {
      guide: "shell.guide",
      shortcuts: "shell.shortcut_sheet",
      tour: "shell.tour",
      open_source_licenses: "shell.licenses",
      about: "",
      check_update: "",
    },
  };
  const names = Object.keys(MENUS);

  let open = $state<string>();
  let focusable = $state(names[0]);
  let bar: HTMLElement;

  const keys = (actionId: string) => {
    const combo = effectiveShortcuts.actions.find((a) => a.actionId === actionId)?.keys[0];
    return combo && keyParts(combo).join("+").replace("Comma", ",");
  };

  // TT-05: no tooltips while a menu is open.
  function show(menu?: string) {
    open = menu;
    if (menu) focusable = menu;
    helpController.setMenuOpen(menu !== undefined);
  }
  $effect(() => () => helpController.setMenuOpen(false));

  const title = (menu: string) => bar.querySelector<HTMLElement>(`[data-menu="${menu}"]`);

  function run(action: ShortcutAction) {
    title(open!)?.focus();
    show();
    void action.run();
  }

  // Tabbing out must not leave a menu open with tooltips suppressed.
  function onfocusout(event: FocusEvent) {
    if (open && event.relatedTarget && !bar.contains(event.relatedTarget as Node)) show();
  }

  async function onkeydown(event: KeyboardEvent) {
    const menu = (event.target as HTMLElement).closest<HTMLElement>("[data-group]")?.dataset.group;
    if (!menu) return;
    const { key } = event;
    if (key === "Escape" && open) {
      show();
      title(menu)?.focus();
    } else if (key === "ArrowLeft" || key === "ArrowRight") {
      const next = names.at((names.indexOf(menu) + (key === "ArrowLeft" ? -1 : 1)) % names.length)!;
      focusable = next;
      if (open) show(next);
      title(next)?.focus();
    } else if (key === "ArrowDown" || key === "ArrowUp") {
      const inside = event.target !== title(menu);
      if (!inside) show(menu);
      await tick();
      const list = [...bar.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')];
      const at = list.indexOf(event.target as HTMLElement);
      const step = key === "ArrowDown" ? 1 : -1;
      list.at(inside ? (at + step) % list.length : step > 0 ? 0 : -1)?.focus();
    } else return;
    event.preventDefault();
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && !bar.contains(e.target as Node)) show();
  }}
/>

<!-- svelte-ignore a11y_interactive_supports_focus (focus sits on the items: roving tabindex) -->
<div role="menubar" aria-label={t("common.shell.menu.label")} bind:this={bar} {onkeydown} {onfocusout}>
  {#each names as menu (menu)}
    <div role="none" data-group={menu}>
      <button
        type="button"
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={open === menu}
        tabindex={focusable === menu ? 0 : -1}
        data-menu={menu}
        data-help-key="common.shell.menu"
        use:help={"common.shell.menu"}
        onclick={() => show(open === menu ? undefined : menu)}>{t(`common.menu.${menu}.title`)}</button
      >
      {#if open === menu}
        <div role="menu" aria-label={t(`common.menu.${menu}.title`)}>
          {#each Object.entries(MENUS[menu]) as [item, actionId] (item)}
            {@const action = actions.find((a) => a.actionId === actionId)}
            {const enabled = $derived(action && (action.enabledWhen?.() ?? true))}
            <button
              type="button"
              role="menuitem"
              tabindex="-1"
              aria-disabled={!enabled}
              title={action ? undefined : t("common.shell.coming_soon")}
              data-help-key="common.shell.menu"
              use:help={{ key: "common.shell.menu", disabledReasonKey: "common.shell.coming_soon" }}
              onclick={() => action && enabled && run(action)}
            >
              <span>{t(`common.menu.${menu}.${item}`)}</span>
              {#if keys(actionId)}<kbd>{keys(actionId)}</kbd>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  [role="menubar"] {
    display: flex;
  }
  [data-group] {
    position: relative;
  }
  [role="menu"] {
    position: absolute;
    top: 100%;
    left: 0;
    z-index: 100;
    display: flex;
    flex-direction: column;
    min-width: 16rem;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
  }
  [role="menu"] button {
    display: flex;
    justify-content: space-between;
    gap: 1.5rem;
    text-align: left;
  }
  [aria-disabled="true"] {
    opacity: 0.5;
  }
</style>
