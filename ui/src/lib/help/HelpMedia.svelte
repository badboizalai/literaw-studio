<script module lang="ts">
  interface Media {
    file: string;
    hiDpiFile?: string;
    posterFile?: string;
    width: 240;
    height: 150;
    bytes: number;
    animated: boolean;
    frames: number;
    durationMs: number;
    loopCount: 1 | 2;
  }

  // Written by `pnpm help:media`. A glob, so a tree without the file still builds (no media).
  const manifest = Object.values(
    import.meta.glob<{ entries: Record<string, Media> }>("../../../../build/help-media.json", {
      eager: true,
      import: "default",
    }),
  )[0];
  const warned: Record<string, true> = {};
</script>

<script lang="ts">
  import { t, tTool } from "../i18n";
  import type { ToolKey } from "../i18n/keys.gen";

  let { toolKey, entries = manifest?.entries ?? {} }: { toolKey: ToolKey; entries?: Record<string, Media> } = $props();

  // shortcut: OS preference only; also read the app setting once one exists.
  const reduced = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  // Both hold a tool key, so they reset by themselves when the key changes.
  let playing = $state<string>();
  let broken = $state<string>();

  const media = $derived(broken === toolKey ? undefined : entries[toolKey]);
  const still = $derived(reduced && playing !== toolKey);
  // The loop count (2) is encoded in the WebP itself; no JS timer.
  const src = $derived(
    media &&
      ((media.animated && still && media.posterFile) ||
        (globalThis.devicePixelRatio > 1 && media.hiDpiFile) ||
        media.file),
  );

  function fail() {
    broken = toolKey;
    if (!warned[toolKey]) console.warn(`help: media for ${toolKey} failed to load`);
    warned[toolKey] = true;
  }

  function decode(event: Event) {
    const img = event.currentTarget as HTMLImageElement;
    const loaded = img.src;
    // A rejection after the tooltip closed or `src` changed is not a broken file.
    img.decode?.().catch(() => img.isConnected && img.src === loaded && fail());
  }
</script>

{#if media}
  <div class="media">
    <img
      {src}
      alt={t("common.tooltip.example_alt", { label: tTool(toolKey, "label") })}
      width="240"
      height="150"
      loading="lazy"
      decoding="async"
      onload={decode}
      onerror={fail}
    />
    {#if reduced && media.animated}
      <button
        type="button"
        data-help-key={toolKey}
        aria-label={t(still ? "common.tooltip.example_play" : "common.tooltip.example_pause")}
        onclick={() => (playing = still ? toolKey : undefined)}
      >
        <span aria-hidden="true">{still ? "▶" : "⏸"}</span>
      </button>
    {/if}
  </div>
{/if}

<style>
  .media {
    position: relative;
    width: 240px;
    height: 150px;
    margin: 6px 0;
  }
  img {
    display: block;
  }
  button {
    position: absolute;
    right: 4px;
    bottom: 4px;
  }
</style>
