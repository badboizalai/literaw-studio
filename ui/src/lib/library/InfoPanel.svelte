<!-- Info panel of one image (SPEC-U02 REQ-U02-17). Key it on imageId: location starts hidden. -->
<script lang="ts">
  import meta from "../../../../locales/_meta.json";
  import { help } from "../help/help.action";
  import { locale, t, tTool } from "../i18n";
  import type { MessageKey } from "../i18n/keys.gen";
  import { commands, type ImageMetaView_Serialize } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import { formatMeta } from "./formatMeta";

  let { imageId, revision = "" }: { imageId: string; revision?: string } = $props();

  let view = $state.raw<ImageMetaView_Serialize>();
  let location = $state(false);
  const intl = $derived(meta[locale.current as keyof typeof meta].intl);
  const rows = $derived(view ? formatMeta(view, intl) : []);

  $effect(() => {
    const [id, include] = [imageId, location];
    void revision; // rating or label changed: read again
    let stale = false;
    unwrap(commands.libGetMetadata(id, include))
      .then((next) => {
        if (!stale) view = next as ImageMetaView_Serialize;
      })
      .catch((e: unknown) => {
        if (e instanceof LiteRawError) showIpcError(e.ipc);
        else console.warn(e);
      });
    return () => (stale = true);
  });
</script>

<aside class="info" aria-label={t("common.library_info.region")}>
  <button type="button" aria-pressed={location} data-help-key="library.info.show_location"
    use:help={"library.info.show_location"} onclick={() => (location = !location)}>
    {tTool("library.info.show_location", "label")}
  </button>
  <dl>
    {#each rows as row (row.id)}
      <dt>{t(`common.library_info.${row.id}` as MessageKey)}</dt>
      <dd>{row.key ? t(row.key) : (row.value ?? "—")}</dd>
    {/each}
  </dl>
</aside>

<style>
  .info {
    width: 16rem;
    overflow: auto;
    padding: 0.5rem;
  }
  button {
    min-height: 24px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.125rem 0.5rem;
  }
  dt {
    color: var(--text-secondary);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
