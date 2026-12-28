<!-- Saves the current edits as a user preset (REQ-L01-16). -->
<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, type PresetGroup } from "../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import GroupPicker from "./GroupPicker.svelte";
  import { defaultGroups, PRESET_GROUPS } from "./groups";

  let { sessionId, onsaved, onclose }: { sessionId: string; onsaved: () => void; onclose: () => void } = $props();

  let panel: HTMLDialogElement;
  let name = $state("");
  let folder = $state("");
  let groups = $state.raw<PresetGroup[]>(defaultGroups(PRESET_GROUPS));
  let busy = $state(false);
  const uid = $props.id();

  onMount(() => {
    panel.showModal();
    return () => panel.close();
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !name.trim() || !groups.length) return;
    busy = true;
    try {
      // shortcut: no category or tag picker; add one when the browser filters by them.
      await unwrap(commands.presetSave(sessionId, { vi: name.trim() }, groups, "general", [], folder.trim() || null));
      onsaved();
      onclose();
    } catch (e) {
      showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
    } finally {
      busy = false;
    }
  }
</script>

<dialog
  bind:this={panel}
  aria-labelledby={uid}
  oncancel={(event) => {
    event.preventDefault();
    if (!busy) onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id={uid}>{tTool("preset.save.name", "label")}</h2>
  <form onsubmit={save}>
    <label>
      {tTool("preset.save.name", "label")}
      <input type="text" required maxlength="80" bind:value={name} data-help-key="preset.save.name" use:help={"preset.save.name"} />
    </label>
    <GroupPicker legend="preset.save.groups" groups={PRESET_GROUPS} bind:selected={groups} />
    <label>
      {tTool("preset.save.folder", "label")}
      <input type="text" maxlength="80" bind:value={folder} data-help-key="preset.save.folder" use:help={"preset.save.folder"} />
    </label>
    <button type="submit" disabled={busy || !name.trim() || !groups.length} data-help-key="preset.save.name">
      {t("common.button.save")}
    </button>
    <button type="button" disabled={busy} data-help-key="common.button.cancel" onclick={onclose}>{t("common.button.cancel")}</button>
  </form>
</dialog>

<style>
  form {
    display: grid;
    gap: var(--sp-3);
  }
</style>
