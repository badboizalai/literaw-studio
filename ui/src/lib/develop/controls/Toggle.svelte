<!-- `bool`, or a 2-value enum with manifest `widget:"toggle"` (first = off). -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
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

  const toolKey = $derived(d.toolKey!);
  const label = $derived(tTool(toolKey, "label"));
  const values = $derived(d.options ?? [false, true]);
  const on = $derived(value === values[1]);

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
  <!-- svelte-ignore a11y_no_static_element_interactions (pointer shortcut; Delete on the switch does the same) -->
  <span ondblclick={reset}
    >{label}{#if value !== d.default}<span class="dot" data-modified aria-hidden="true">◆</span>{/if}</span
  >
  <button
    type="button"
    role="switch"
    aria-checked={on}
    aria-label={label}
    aria-disabled={disabled}
    data-help-key={toolKey}
    use:help={{ key: toolKey, disabledReasonKey }}
    onclick={() => {
      if (!disabled) committer.push(d.path, values[on ? 0 : 1]);
    }}
    {onkeydown}><span class="knob"></span></button
  >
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
    display: flex;
    width: 32px;
    padding: 2px;
    border: 1px solid var(--text-secondary);
    border-radius: 9px;
    background: none;
  }
  button[aria-checked="true"] {
    justify-content: flex-end;
    background: var(--accent);
  }
  button[aria-disabled="true"] {
    opacity: 0.5;
  }
  .knob {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text-primary);
  }
</style>
