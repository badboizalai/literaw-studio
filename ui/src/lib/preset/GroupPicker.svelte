<script lang="ts">
  import { help } from "../help/help.action";
  import { tTool } from "../i18n";
  import type { ToolKey } from "../i18n/keys.gen";
  import type { PresetGroup } from "../ipc/bindings";
  import { PRESET_GROUPS } from "./groups";

  let { legend, groups, selected = $bindable() }: {
    legend: ToolKey;
    groups: readonly PresetGroup[];
    selected: PresetGroup[];
  } = $props();

  // Always in PresetGroup order, whatever the click order.
  function toggle(group: PresetGroup, on: boolean) {
    selected = PRESET_GROUPS.filter((g) => (g === group ? on : selected.includes(g)));
  }
</script>

<fieldset>
  <legend>{tTool(legend, "label")}</legend>
  {#each groups as group (group)}
    {const key = $derived<ToolKey>(`preset.group.${group}`)}
    <label>
      <input
        type="checkbox"
        value={group}
        checked={selected.includes(group)}
        data-help-key={key}
        {@attach (node) => help(node, key).destroy}
        onchange={(e) => toggle(group, e.currentTarget.checked)}
      />
      {tTool(key, "label")}
    </label>
  {/each}
</fieldset>

<style>
  fieldset {
    display: grid;
    gap: var(--sp-2);
  }
</style>
