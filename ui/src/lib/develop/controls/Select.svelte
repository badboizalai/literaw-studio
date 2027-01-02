<!-- `enum` with more than 4 options. -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { MessageKey } from "../../i18n/keys.gen";
  import type { ParamCommitter } from "../params/commit";
  import type { ControlDescriptor } from "./ControlFactory";

  interface Props {
    d: ControlDescriptor;
    value: unknown;
    committer: Pick<ParamCommitter, "push">;
    disabled?: boolean;
    disabledReasonKey?: MessageKey;
  }
  let { d, value, committer, disabled = false, disabledReasonKey }: Props = $props();

  // Widened to string in the option label: the ToolKey union times the template exceeds what TypeScript can compare.
  const toolKey = $derived(d.toolKey!);
  const label = $derived(tTool(toolKey, "label"));
  const options = $derived(d.options ?? []);

  function reset() {
    if (!disabled && value !== d.default) committer.push(d.path, null);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Delete" && e.key !== "Backspace") return;
    e.preventDefault();
    e.stopPropagation();
    reset();
  }
</script>

<div class="row">
  <!-- svelte-ignore a11y_no_static_element_interactions (pointer shortcut; Delete on the list does the same) -->
  <span ondblclick={reset}
    >{label}{#if value !== d.default}<span class="dot" data-modified aria-hidden="true">◆</span>{/if}</span
  >
  <!-- The wrapper carries the tooltip: a disabled select gets no pointer events. -->
  <span use:help={{ key: toolKey, disabledReasonKey }}>
    <!-- shortcut: native type-ahead only; add the CMP-14 search box when a list passes 12 options. -->
    <select
      aria-label={label}
      data-help-key={toolKey}
      {disabled}
      {onkeydown}
      onchange={(e) => committer.push(d.path, options[e.currentTarget.selectedIndex])}
    >
      {#each options as option (option)}
        <option selected={option === value}>{t(`${toolKey as string}.option.${option}`)}</option>
      {/each}
    </select>
  </span>
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .dot {
    margin-left: var(--sp-1);
    color: var(--accent);
    font-size: var(--fs-xs);
  }
</style>
