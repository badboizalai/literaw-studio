<!-- The selected preset: Amount, groups, apply, detached notice (REQ-L01-08, -09, -12). -->
<script lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, type PresetGroup, type PresetSummary_Serialize } from "../ipc/bindings";
  import { unwrap } from "../ipc/client";
  import GroupPicker from "./GroupPicker.svelte";

  let { preset, name, amount, detached, badges = [], groups = $bindable(), onamount, onapply, onfavorite, onuninstall }: {
    preset: PresetSummary_Serialize;
    name: string;
    amount: number;
    detached: boolean;
    badges?: string[];
    groups: PresetGroup[];
    onamount: (value: number) => void;
    onapply: () => void;
    onfavorite: () => void;
    onuninstall: () => void;
  } = $props();

  const uid = $props.id();
  const isXmp = $derived(preset.id.startsWith("x_"));
  let xmpNotice = $state(false);

  $effect(() => {
    xmpNotice = false;
    if (!isXmp) return;
    let active = true;
    const id = preset.id;
    unwrap(commands.presetGet(id))
      .then((res) => {
        if (!active) return;
        const extra = (res.preset as { extra?: Record<string, unknown> } | undefined)?.extra;
        const low = extra?.xmp_accuracy === "low";
        const unsupported = Number(extra?.xmp_unsupported_count ?? 0) > 0;
        xmpNotice = low || unsupported;
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  function onkeydown(event: KeyboardEvent) {
    const step = { ArrowUp: 5, ArrowRight: 5, ArrowDown: -5, ArrowLeft: -5 }[event.key];
    if (!step || !event.shiftKey) return;
    event.preventDefault();
    onamount(amount + step);
  }
</script>

<section aria-labelledby={uid}>
  <h3 id={uid}>{name}</h3>
  {#if badges.length}
    <p>{badges.join(" · ")}</p>
  {/if}
  {#if isXmp}
    <p class="xmp-badge">
      <span data-help-key="preset.import.badge_xmp" use:help={"preset.import.badge_xmp"}>
        {tTool("preset.import.badge_xmp", "label")}
      </span>
      {#if xmpNotice}
        <span
          role="img"
          aria-label={tTool("preset.import.badge_xmp", "tooltip_short")}
          title={tTool("preset.import.badge_xmp", "tooltip_short")}
        >ⓘ</span>
      {/if}
    </p>
  {/if}
  {#if preset.source === "pack"}
    <p>{t(preset.verified ? "common.preset.pack_verified" : "common.preset.pack_unverified")}</p>
  {/if}
  {#if detached}
    <p role="status">
      <strong>{tTool("preset.card.detached", "label")}</strong>
      <span>{tTool("preset.card.detached", "tooltip_short")}</span>
    </p>
  {/if}
  <label>
    {tTool("preset.card.amount", "label")}
    <input
      type="range"
      min="0"
      max="200"
      step="1"
      value={amount}
      aria-valuetext={`${amount}%`}
      disabled={detached}
      data-help-key="preset.card.amount"
      use:help={"preset.card.amount"}
      oninput={(e) => onamount(e.currentTarget.valueAsNumber)}
      {onkeydown}
    />
    <output>{amount}%</output>
  </label>
  <GroupPicker legend="preset.card.groups" groups={preset.groups} bind:selected={groups} />
  <button type="button" disabled={!groups.length} data-help-key="preset.card.apply" use:help={"preset.card.apply"} onclick={onapply}>
    {tTool("preset.card.apply", "label")}
  </button>
  <button type="button" aria-pressed={preset.favorite} data-help-key="preset.card.favorite" use:help={"preset.card.favorite"} onclick={onfavorite}>
    {tTool("preset.card.favorite", "label")}
  </button>
  {#if preset.packId}
    <button type="button" data-help-key="preset.pack.uninstall" use:help={"preset.pack.uninstall"} onclick={onuninstall}>
      {tTool("preset.pack.uninstall", "label")}
    </button>
  {/if}
</section>

<style>
  label {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  input {
    flex: 1;
    min-width: 0;
  }
</style>
