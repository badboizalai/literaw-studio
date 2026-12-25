<script lang="ts">
  import { fromAction } from "svelte/attachments";
  import { help, type HelpParams } from "../../help/help.action";
  import { tTool } from "../../i18n";

  let { checked = $bindable(false), disabled = false }: {
    checked?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<label {@attach fromAction(help, (): HelpParams => "retouch.face.group_mode")}>
  <input type="checkbox" bind:checked {disabled} data-help-key="retouch.face.group_mode" />
  {tTool("retouch.face.group_mode", "label")}
</label>
