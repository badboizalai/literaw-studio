<script lang="ts">
  import { t, tTool } from "../i18n";
  import type { ResizeMode } from "../ipc/bindings";
  import { choice, number, toggle, type SectionProps } from "./FormatSection.svelte";

  let { settings = $bindable() }: SectionProps = $props();

  const MODES: { [K in ResizeMode["kind"]]: Extract<ResizeMode, { kind: K }> } = {
    none: { kind: "none" },
    longEdge: { kind: "longEdge", px: 2048 },
    shortEdge: { kind: "shortEdge", px: 1080 },
    widthHeight: { kind: "widthHeight", w: 1920, h: 1080 },
    percent: { kind: "percent", pct: 50 },
    megapixels: { kind: "megapixels", mp: 12 },
  };
  const PIXELS = { min: 1, max: 65000 };
  const mode = $derived(settings.resize.mode);
</script>

{@render choice(
  "export.size.resize",
  mode.kind,
  [
    ["none", "common.export.size_mode.none"],
    ["longEdge", "common.export.size_mode.long_edge"],
    ["shortEdge", "common.export.size_mode.short_edge"],
    ["widthHeight", "common.export.size_mode.width_height"],
    ["percent", "common.export.size_mode.percent"],
    ["megapixels", "common.export.size_mode.megapixels"],
  ],
  (kind) => (settings.resize.mode = { ...MODES[kind] }),
)}
{#if mode.kind === "longEdge" || mode.kind === "shortEdge"}
  {@const m = mode}
  {@render number("export.size.px", "export.size.resize", t("common.export.size_value.px"), m.px, PIXELS, (v) => (m.px = v))}
{:else if mode.kind === "widthHeight"}
  {@const m = mode}
  {@render number("export.size.w", "export.size.resize", t("common.export.size_value.w"), m.w, PIXELS, (v) => (m.w = v))}
  {@render number("export.size.h", "export.size.resize", t("common.export.size_value.h"), m.h, PIXELS, (v) => (m.h = v))}
{:else if mode.kind === "percent"}
  {@const m = mode}
  {@render number(
    "export.size.pct",
    "export.size.resize",
    t("common.export.size_value.pct"),
    m.pct ?? 100,
    { min: 1, max: 400, step: "any" },
    (v) => (m.pct = v),
  )}
{:else if mode.kind === "megapixels"}
  {@const m = mode}
  {@render number(
    "export.size.mp",
    "export.size.resize",
    t("common.export.size_value.mp"),
    m.mp ?? 12,
    { min: 0.1, max: 400, step: "any" },
    (v) => (m.mp = v),
  )}
{/if}
{#if mode.kind !== "none"}
  {@render toggle("export.size.allow_upscale", settings.resize.allowUpscale, (v) => (settings.resize.allowUpscale = v))}
{/if}
{@render number(
  "export.size.dpi",
  "export.size.dpi",
  tTool("export.size.dpi", "label"),
  settings.resize.dpi,
  { min: 1, max: 2400 },
  (v) => (settings.resize.dpi = v),
)}
{@render choice(
  "export.size.sharpen",
  settings.sharpen.for,
  [
    ["none", "common.export.sharpen_for.none"],
    ["screen", "common.export.sharpen_for.screen"],
    ["matte", "common.export.sharpen_for.matte"],
    ["glossy", "common.export.sharpen_for.glossy"],
  ],
  (v) => (settings.sharpen.for = v),
)}
{#if settings.sharpen.for !== "none"}
  {@render choice(
    "export.size.sharpen_amount",
    settings.sharpen.amount,
    [
      ["low", "common.export.sharpen_amount.low"],
      ["standard", "common.export.sharpen_amount.standard"],
      ["high", "common.export.sharpen_amount.high"],
    ],
    (v) => (settings.sharpen.amount = v),
  )}
{/if}
