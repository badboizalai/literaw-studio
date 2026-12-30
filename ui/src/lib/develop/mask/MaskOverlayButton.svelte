<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import type { OverlayMode } from "../../ipc/bindings";

  let { toolKey, mode, disabled, toggle }: {
    toolKey: ToolKey;
    mode: OverlayMode;
    disabled: boolean;
    toggle: () => void;
  } = $props();
</script>

<button
  type="button"
  {disabled}
  aria-pressed={mode !== "off"}
  data-help-key={toolKey}
  use:help={{ key: toolKey }}
  onclick={toggle}
>{tTool(toolKey, "label")}</button>
