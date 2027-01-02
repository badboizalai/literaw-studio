<!-- `enum` with up to 4 options: a radiogroup, arrows move and select. -->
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
  const selected = $derived(Math.max(0, options.indexOf(value)));

  function reset() {
    if (!disabled && value !== d.default) committer.push(d.path, null);
  }
  function choose(i: number) {
    if (!disabled && options[i] !== value) committer.push(d.path, options[i]);
  }
  function onkeydown(e: KeyboardEvent & { currentTarget: HTMLElement }, i: number) {
    const move = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (move) {
      const next = (i + move + options.length) % options.length;
      e.currentTarget.parentElement!.querySelectorAll("button")[next].focus();
      choose(next);
    } else if (e.key === "Delete" || e.key === "Backspace") reset();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="row">
  <!-- svelte-ignore a11y_no_static_element_interactions (pointer shortcut; Delete on an option does the same) -->
  <span ondblclick={reset}
    >{label}{#if value !== d.default}<span class="dot" data-modified aria-hidden="true">◆</span>{/if}</span
  >
  <div role="radiogroup" aria-label={label} use:help={{ key: toolKey, disabledReasonKey }}>
    {#each options as option, i (option)}
      <button
        type="button"
        role="radio"
        aria-checked={option === value}
        aria-disabled={disabled}
        tabindex={i === selected ? 0 : -1}
        data-help-key={toolKey}
        onclick={() => choose(i)}
        onkeydown={(e) => onkeydown(e, i)}>{t(`${toolKey as string}.option.${option}`)}</button
      >
    {/each}
  </div>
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
  button {
    border: 1px solid var(--border);
    background: none;
    color: inherit;
    font: inherit;
  }
  button[aria-checked="true"] {
    background: var(--bg-hover);
    font-weight: 700;
    text-decoration: underline;
  }
  button[aria-disabled="true"] {
    color: var(--text-disabled);
  }
</style>
