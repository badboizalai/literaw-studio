<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { UiLevel } from "../../shell/registry/panels";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import type { ParamCommitter } from "../params/commit";
  import { panelManifest, type DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & { level: UiLevel; committer: Pick<ParamCommitter, "reset"> };
  let { catalog, store, committer, level }: Props = $props();

  const panel = panelManifest("edit.effects");
  const modes = ["bloom", "orton"] as const;
  const modeKey = "effects.glow.mode";
  const groups = $derived(panel.groups.map(({ id, items }) => ({
    id,
    controls: items.flatMap((item) => {
      if (!("path" in item)) return [];
      const meta = catalog.find((entry) => entry.path === item.path);
      if (!meta?.i18n || (level !== "advanced" && meta.tier === "advanced")) return [];
      return [controlFactory.describe(meta, "widget" in item && item.widget === "select" ? { kind: "select" } : {})];
    }),
  })));

  function resetMode(event: KeyboardEvent, path: string, defaultValue: unknown) {
    if (event.key !== "Delete" && event.key !== "Backspace") return;
    event.preventDefault();
    event.stopPropagation();
    if (store.get(path) !== defaultValue) committer.push(path, null);
  }
</script>

<div class="heading">
  <h2>{tTool("effects.panel.main", "label")}</h2>
  <button
    type="button"
    data-help-key="edit.panel.reset"
    use:help={"edit.panel.reset"}
    onclick={() => void committer.reset("section", panel.resetSections)}>{tTool("edit.panel.reset", "label")}</button
  >
</div>
{#each groups as group (group.id)}
  <div class="group">
    {#each group.controls as d (d.path)}
      {#if d.kind === "select"}
        <label class="mode" use:help={modeKey}>
          <span>{tTool(modeKey, "label")}</span>
          <select
            data-help-key={modeKey}
            value={store.get(d.path)}
            onchange={(event) => committer.push(d.path, event.currentTarget.value)}
            onkeydown={(event) => resetMode(event, d.path, d.default)}
          >
            {#each modes as mode (mode)}
              <option value={mode}>{t(`common.effects.glow_mode.${mode}`)}</option>
            {/each}
          </select>
        </label>
      {:else}
        <!-- Slider attaches help from its catalog descriptor. -->
        <!-- eslint-disable-next-line literaw/require-help-key -->
        <Slider {d} value={store.get(d.path) as number} {committer} />
      {/if}
    {/each}
  </div>
{/each}

<style>
  .heading,
  .mode {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: var(--sp-1) var(--sp-2);
  }
  h2 {
    font-size: inherit;
    margin: 0;
  }
  .mode select {
    max-inline-size: 100%;
  }
  .group {
    margin-block-start: var(--sp-2);
    padding-block-start: var(--sp-2);
    border-block-start: 1px solid var(--border);
  }
</style>
