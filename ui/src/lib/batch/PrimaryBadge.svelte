<script lang="ts">
  import { help } from "../help/help.action";
  import { t } from "../i18n";

  const tool = "batch.primary.image";
</script>

<span data-help-key={tool} {@attach (node) => help(node, tool).destroy}>
  <span aria-hidden="true">◆</span> {t("batch.primary.image.label")}
</span>

<style>
  span[data-help-key] {
    position: absolute;
    inset: var(--sp-2) auto auto var(--sp-2);
    padding-inline: var(--sp-2);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
  }
</style>
