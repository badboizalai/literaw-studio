<script lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { Destination } from "../ipc/bindings";
  import { choice, type SectionProps } from "./FormatSection.svelte";

  let { settings = $bindable() }: SectionProps = $props();

  const DESTINATIONS: { [K in Destination["kind"]]: Extract<Destination, { kind: K }> } = {
    sameAsSource: { kind: "sameAsSource" },
    subfolder: { kind: "subfolder", name: "Export" },
    folder: { kind: "folder", path: "" },
  };
  const destination = $derived(settings.destination);
</script>

{@render choice(
  "export.file.destination",
  destination.kind,
  [
    ["sameAsSource", "common.export.destination.same_as_source"],
    ["subfolder", "common.export.destination.subfolder"],
    ["folder", "common.export.destination.folder"],
  ],
  (kind) => (settings.destination = { ...DESTINATIONS[kind] }),
)}
{#if destination.kind === "subfolder"}
  {@const d = destination}
  <label for="export.file.subfolder">{t("common.export.dialog.subfolder")}</label>
  <input id="export.file.subfolder" maxlength="64" bind:value={d.name} use:help={"export.file.destination"} />
{:else if destination.kind === "folder"}
  {@const d = destination}
  <!-- shortcut: the path is typed; add a folder picker when the app gets a file dialog plugin. -->
  <label for="export.file.folder">{t("common.export.dialog.folder")}</label>
  <input id="export.file.folder" bind:value={d.path} use:help={"export.file.destination"} />
{/if}
<label for="export.file.naming">{tTool("export.file.naming", "label")}</label>
<input
  id="export.file.naming"
  maxlength="200"
  bind:value={settings.filenameTemplate}
  use:help={"export.file.naming"}
/>
{@render choice(
  "export.file.overwrite",
  settings.overwrite,
  [
    ["rename", "common.export.conflict.rename"],
    ["skip", "common.export.conflict.skip"],
    ["ask", "common.export.conflict.ask"],
  ],
  (v) => (settings.overwrite = v),
)}
