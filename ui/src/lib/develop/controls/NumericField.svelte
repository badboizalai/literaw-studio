<!-- CMP-02: the value as a button; a click turns it into an input (control-mapping.md §4). -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { locale, tTool } from "../../i18n";
  import type { ControlDescriptor } from "./ControlFactory";
  import { formatNumeric, parseNumeric } from "./numeric";
  import { decimals } from "./scales";

  interface Props {
    d: ControlDescriptor;
    value: number;
    oncommit: (value: number) => void;
    /** Called after Enter or Esc, so the owner can take the focus back. */
    onclose?: () => void;
    editing?: boolean;
    disabled?: boolean;
  }
  let { d, value, oncommit, onclose, editing = $bindable(false), disabled = false }: Props = $props();

  let draft = "";
  let initial = "";
  let invalid = $state(false);
  let notice = $state("");

  const name = $derived(tTool(d.toolKey!, "label"));
  const text = $derived(formatNumeric(value, d, locale.current));

  function focusInput(node: HTMLInputElement) {
    const digits = decimals(d.step ?? 1);
    draft = initial = new Intl.NumberFormat(locale.current, {
      useGrouping: false,
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(value);
    invalid = false;
    notice = "";
    node.value = draft;
    node.focus();
    node.select();
  }

  /** False: the text cannot be read, nothing was patched. */
  function commit(): boolean {
    if (draft === initial) return true;
    const r = parseNumeric(draft, d);
    if (!r.ok) {
      invalid = true;
      notice = tTool("edit.control.invalid_number", "label");
      return false;
    }
    if (r.clamped) {
      const show = (v: number) => formatNumeric(v, d, locale.current);
      notice = tTool("edit.control.clamped", "label", { value: show(r.value), min: show(d.min!), max: show(d.max!) });
    }
    initial = draft;
    if (r.value !== value) oncommit(r.value);
    return true;
  }

  function close() {
    editing = false;
    onclose?.();
  }

  function onkeydown(e: KeyboardEvent) {
    // Tab is left to the browser: blur confirms and focus moves on.
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" || commit()) close();
  }

  function onblur() {
    if (!editing) return;
    commit();
    editing = false;
  }
</script>

{#if editing}
  <input
    type="text"
    inputmode="decimal"
    aria-label={name}
    aria-invalid={invalid}
    use:help={"edit.control.numeric_entry"}
    use:focusInput
    oninput={(e) => {
      draft = e.currentTarget.value;
      invalid = false;
    }}
    {onkeydown}
    {onblur}
  />
{:else}
  <button
    type="button"
    class="value"
    aria-label="{name}: {text}"
    aria-disabled={disabled}
    use:help={"edit.control.numeric_entry"}
    onclick={() => {
      if (!disabled) editing = true;
    }}>{text}</button
  >
{/if}
<span class="notice" aria-live="polite">{notice}</span>

<style>
  .value,
  input {
    width: 7em;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    background: none;
    color: inherit;
    font: inherit;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  input {
    border-color: var(--border);
    background: var(--bg-app);
  }
  input[aria-invalid="true"] {
    border-color: var(--danger);
    border-style: dashed;
  }
  .notice {
    grid-column: 1 / -1;
    color: var(--warning);
    font-size: var(--fs-xs);
  }
  .notice:empty {
    position: absolute;
  }
</style>
