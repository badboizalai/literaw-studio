<script module lang="ts">
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import type { ToolKey } from "../i18n/keys.gen";
  import type { ExportSettings_Serialize as Settings } from "../ipc/bindings";

  export type SectionProps = { settings: Settings };
  type Options<T> = readonly (readonly [value: T, messageKey: string])[];

  // Field markup shared by the sections of the dialog.
  export { choice, number, toggle };

  const FORMATS: Record<"jpeg" | "tiff" | "png", Settings["format"]> = {
    jpeg: { kind: "jpeg", quality: 92, subsampling: "auto", progressive: false },
    tiff: { kind: "tiff", bits: "16", compression: "lzw" },
    png: { kind: "png", bits: "8" },
  };
</script>

<script lang="ts">
  let { settings = $bindable() }: SectionProps = $props();
</script>

{#snippet choice<T extends string>(key: ToolKey, value: T, options: Options<T>, set: (value: T) => void)}
  <label for={key}>{tTool(key, "label")}</label>
  <select id={key} {value} use:help={key} onchange={(e) => set(e.currentTarget.value as T)}>
    {#each options as [option, message] (option)}<option value={option}>{t(message)}</option>{/each}
  </select>
{/snippet}

{#snippet toggle(key: ToolKey, checked: boolean, set: (checked: boolean) => void)}
  <label for={key}>{tTool(key, "label")}</label>
  <input id={key} type="checkbox" {checked} use:help={key} onchange={(e) => set(e.currentTarget.checked)} />
{/snippet}

<!-- While typing, only valid numbers reach the settings; leaving the field clamps the rest. -->
{#snippet number(
  id: string,
  key: ToolKey,
  label: string,
  value: number,
  { min, max, step = 1 }: { min: number; max: number; step?: 1 | "any" },
  set: (value: number) => void,
)}
  <label for={id}>{label}</label>
  <input
    {id}
    type="number"
    {min}
    {max}
    {step}
    {value}
    use:help={key}
    oninput={(e) => {
      const next = e.currentTarget.valueAsNumber;
      if (next >= min && next <= max && (step === "any" || Number.isInteger(next))) set(next);
    }}
    onchange={(e) => {
      const typed = e.currentTarget.valueAsNumber;
      const next = Number.isNaN(typed) ? value : Math.min(max, Math.max(min, step === 1 ? Math.round(typed) : typed));
      set(next);
      e.currentTarget.value = String(next);
    }}
  />
{/snippet}

{@render choice(
  "export.file.format",
  settings.format.kind as keyof typeof FORMATS,
  [
    ["jpeg", "common.export.format.jpeg"],
    ["tiff", "common.export.format.tiff"],
    ["png", "common.export.format.png"],
  ],
  (kind) => (settings.format = { ...FORMATS[kind] }),
)}
{#if settings.format.kind === "jpeg"}
  {@const format = settings.format}
  <label for="export.file.quality">{tTool("export.file.quality", "label")}</label>
  <span class="slider">
    <input
      id="export.file.quality"
      type="range"
      min="1"
      max="100"
      value={format.quality}
      use:help={"export.file.quality"}
      oninput={(e) => (format.quality = e.currentTarget.valueAsNumber)}
    />
    <output for="export.file.quality">{format.quality}</output>
  </span>
  {@render choice(
    "export.file.subsampling",
    format.subsampling,
    [
      ["auto", "common.export.subsampling.auto"],
      ["s444", "common.export.subsampling.s444"],
      ["s422", "common.export.subsampling.s422"],
      ["s420", "common.export.subsampling.s420"],
    ],
    (v) => (format.subsampling = v),
  )}
  {@render toggle("export.file.progressive", format.progressive, (v) => (format.progressive = v))}
{:else if settings.format.kind !== "avif"}
  {@const format = settings.format}
  {@render choice(
    "export.file.bit_depth",
    format.bits,
    [
      ["8", "common.export.bits.b8"],
      ["16", "common.export.bits.b16"],
    ],
    (v) => (format.bits = v),
  )}
  {#if format.kind === "tiff"}
    {@render choice(
      "export.file.compression",
      format.compression,
      [
        ["none", "common.export.compression.none"],
        ["lzw", "common.export.compression.lzw"],
        ["deflate", "common.export.compression.deflate"],
      ],
      (v) => (format.compression = v),
    )}
  {/if}
{/if}
{@render choice(
  "export.color.space",
  settings.colorSpace,
  [
    ["srgb", "common.export.color_space.srgb"],
    ["displayP3", "common.export.color_space.display_p3"],
    ["adobeRgb", "common.export.color_space.adobe_rgb"],
    ["rec2020", "common.export.color_space.rec2020"],
  ],
  (v) => (settings.colorSpace = v),
)}
{@render toggle("export.color.embed_icc", settings.embedIcc, (v) => (settings.embedIcc = v))}

<style>
  .slider {
    display: flex;
    gap: var(--sp-2);
  }
  .slider input {
    flex: 1;
  }
</style>
