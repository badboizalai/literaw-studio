<script lang="ts">
  import { help } from "../../../help/help.action";
  import { tTool } from "../../../i18n";
  import { MAX_R, MIN_R, type Brush, type HealController } from "./heal.svelte";

  let { heal }: { heal?: HealController } = $props();

  const MODES = [["heal", "retouch.heal.spot", "H"], ["clone", "retouch.heal.clone", "C"], ["remove", "retouch.heal.remove", "R"]] as const;
  const current = $derived(heal?.current);
  const shown = $derived<Brush | undefined>(current ?? heal?.brush);
</script>

{#snippet slider(field: keyof Brush, key: "retouch.heal.size" | "retouch.heal.feather" | "retouch.heal.opacity", min: number, max: number, step: number, value: number)}
  <label>
    <span>{tTool(key, "label")}</span>
    <input type="range" {min} {max} {step} {value} data-help-key={key} use:help={key}
      oninput={(e) => heal?.set(field, e.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

{#if heal && shown}
  <section class="heal">
    <div class="row">
      {#each MODES as [mode, key, shortcut] (mode)}
        <button type="button" data-help-key={key} use:help={{ key, shortcut: [shortcut] }}
          aria-pressed={heal.mode === mode} onclick={() => heal.toggle(mode)}>{tTool(key, "label")}</button>
      {/each}
    </div>
    {@render slider("r", "retouch.heal.size", MIN_R, MAX_R, 0.001, shown.r)}
    {@render slider("feather", "retouch.heal.feather", 0, 100, 1, shown.feather)}
    {@render slider("opacity", "retouch.heal.opacity", 0, 1, 0.01, shown.opacity)}
    <div class="row">
      <button type="button" data-help-key="retouch.heal.sample_source" use:help={{ key: "retouch.heal.sample_source", shortcut: ["Alt", "Enter"] }}
        aria-pressed={heal.picking} disabled={!heal.mode || heal.mode === "remove"}
        onclick={() => (heal.picking = !heal.picking)}>{tTool("retouch.heal.sample_source", "label")}</button>
      <button type="button" data-help-key="retouch.heal.pick_again" use:help={"retouch.heal.pick_again"}
        disabled={!current?.source} onclick={() => heal.pickAgain()}>{tTool("retouch.heal.pick_again", "label")}</button>
      <button type="button" data-help-key="retouch.heal.clear_all" use:help={"retouch.heal.clear_all"}
        disabled={!heal.ops.length} onclick={() => heal.clearAll()}>{tTool("retouch.heal.clear_all", "label")}</button>
    </div>
    <div role="status">
      {#each [...heal.busy] as opId (opId)}
        <div class="row">
          <span>{tTool("retouch.heal.finishing", "label")}</span>
          <button type="button" data-help-key="retouch.heal.cancel" use:help={"retouch.heal.cancel"}
            onclick={() => heal.cancel(opId)}>{tTool("retouch.heal.cancel", "label")}</button>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .heal,
  label {
    display: grid;
    gap: var(--sp-1);
  }
  .heal {
    gap: var(--sp-2);
    padding-block: var(--sp-2);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
  }
  button[aria-pressed="true"] {
    outline: 2px solid var(--accent);
  }
</style>
