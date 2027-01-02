<!-- Context of the open image (REQ-L04-04, -22). Selecting is metadata-only; editing goes through the card. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, type ContextSummary } from "../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import ContextCard from "./ContextCard.svelte";

  let { sessionId, revision, current = $bindable() }: {
    sessionId: string;
    /** Changes when the preset library changes, which changes the recommendations. */
    revision: unknown;
    current?: ContextSummary;
  } = $props();

  let contexts = $state.raw<ContextSummary[]>([]);
  let image = $state.raw<{ sessionId: string; imageId: string }>();
  let contextId = $state<string | null>(null);
  const imageId = $derived(image?.sessionId === sessionId ? image.imageId : undefined);

  $effect(() => {
    current = contexts.find((c) => c.id === contextId);
  });

  // Passive reads only warn: without them the selector stays hidden.
  $effect(() => {
    void revision;
    unwrap(commands.ctxList()).then((list) => (contexts = list)).catch(console.warn);
  });

  async function read(session: string) {
    const state = await unwrap(commands.appGetState());
    const found = state.openSessions.find((s) => s.sessionId === session);
    if (!found) return;
    const id = await unwrap(commands.ctxGet(found.imageId));
    if (session !== sessionId) return;
    image = { sessionId: session, imageId: found.imageId };
    contextId = id;
  }

  $effect(() => {
    const session = sessionId;
    contextId = null;
    untrack(() => read(session)).catch(console.warn);
  });

  const report = (e: unknown) => showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));

  async function select(value: string) {
    const target = imageId;
    if (!target) return;
    try {
      const results = await unwrap(commands.ctxSetForImages([target], value || null));
      const failed = results.find((r) => r.error)?.error;
      if (failed) showIpcError(failed);
      await read(sessionId);
    } catch (e) {
      report(e);
    }
  }
</script>

{#if contexts.length}
  <div class="context">
    <label>
      {tTool("context.profile.select", "label")}
      <select
        disabled={!imageId}
        value={contextId ?? ""}
        data-help-key="context.profile.select"
        use:help={"context.profile.select"}
        onchange={(e) => void select(e.currentTarget.value)}
      >
        <option value="">{t("common.context.none")}</option>
        {#each contexts as c (c.id)}
          <option value={c.id}>{t(c.nameKey)}</option>
        {/each}
      </select>
    </label>
    {#if current}
      <ContextCard context={current} {sessionId} />
    {/if}
  </div>
{/if}

<style>
  .context,
  label {
    display: grid;
    gap: var(--sp-2);
  }
  select {
    min-width: 0;
    width: 100%;
  }
</style>
