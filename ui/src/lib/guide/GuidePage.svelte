<script lang="ts">
  import { tick } from "svelte";
  import type { createGuideNav } from "./guideNav.svelte";
  import type { GuideRef } from "./moduleAnchors";

  let { entry, onopen }: {
    entry: NonNullable<ReturnType<typeof createGuideNav>["current"]>;
    onopen: (ref: GuideRef) => void;
  } = $props();
  let article: HTMLElement;

  $effect(() => {
    const anchor = entry.ref.split("#")[1];
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      const heading = anchor
        ? article.querySelector<HTMLElement>(`[id="${anchor}"]`)
        : article.querySelector<HTMLElement>("h1, h2, h3");
      if (heading) {
        heading.tabIndex = -1;
        heading.scrollIntoView?.({ block: "start" });
        heading.focus({ preventScroll: true });
      }
    });
    return () => { cancelled = true; };
  });

  function onclick(event: MouseEvent) {
    const href = (event.target as Element).closest("a")?.getAttribute("href");
    if (!href) return;
    event.preventDefault();
    const [file] = entry.ref.split("#");
    const ref = href.startsWith("#") ? file + href : href.replace(/^guide:(?:\/\/)?/, "");
    if (/^\d{2}-[a-z0-9-]+(?:#[a-z0-9-]+)?$/.test(ref)) {
      onopen((ref.includes("#") ? ref : `${ref}#`) as GuideRef);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (Delegates native link activation, including Enter.) -->
<article lang={entry.shownLocale} bind:this={article} {onclick}>
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- Guide HTML is sanitized and checked against an allowlist at build time. -->
  {@html entry.html}
</article>

<style>
  article { overflow-wrap: anywhere; }
  article :global(img) { max-width: 100%; height: auto; }
  article :global(pre) { overflow: auto; }
</style>
