<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { help } from "../../help/help.action";
  import { has, t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import AiMaskButtons, { type AiMaskCreated } from "./AiMaskButtons.svelte";

  interface MaskRow {
    id: string;
    type: string;
    name?: string;
    name_key?: string;
    invert?: boolean;
  }

  const defaults = {
    brush: { type: "brush" },
    linear: { type: "linear", p0: [0.5, 0.3], p1: [0.5, 0.7] },
    radial: { type: "radial", c: [0.5, 0.5], rx: 0.2, ry: 0.15, angle_deg: 0, edge: 0.5 },
  } as const;
  const tools = ["brush", "linear", "radial"] as const;

  const operators = ["add", "subtract", "intersect"] as const;
  type Operator = (typeof operators)[number];
  type PanelAction = Operator | "rename" | "remove" | "duplicate" | "reorder";

  const defaultToolKeys: Record<PanelAction, ToolKey> = {
    add: "edit.mask.add_subtract",
    subtract: "edit.mask.add_subtract",
    intersect: "edit.mask.intersect",
    rename: "edit.mask.rename",
    remove: "edit.mask.delete",
    duplicate: "edit.mask.duplicate",
    reorder: "edit.mask.add_subtract",
  };

  let { sessionId, store, toolKeys = defaultToolKeys, selectedId = $bindable(null) }: {
    sessionId?: string;
    store: Pick<DevelopParamStore, "get"> & { sessionId?: string };
    toolKeys?: Record<PanelAction, ToolKey>;
    selectedId?: string | null;
  } = $props();

  const activeSessionId = $derived(sessionId ?? store.sessionId ?? "");
  const suggestionIds = new SvelteSet<string>();

  const masks = $derived.by(() => {
    const value = store.get("/masks");
    return Array.isArray(value)
      ? value.filter((entry): entry is MaskRow => !!entry && typeof entry.id === "string" && typeof entry.type === "string")
      : [];
  });
  const selected = $derived(masks.find(({ id }) => id === selectedId));
  let busy = $state(false);
  let error = $state<ReturnType<typeof normalizeError>>();
  let name = $state("");
  let operator = $state<Operator | "">("");

  function maskToolKey(type: string): ToolKey {
    switch (type) {
      case "brush": return "edit.mask.brush";
      case "linear": return "edit.mask.linear";
      case "radial": return "edit.mask.radial";
      case "luminance": return "edit.mask.range_luma";
      case "color": return "edit.mask.range_color";
      default: return "edit.mask.add_subtract";
    }
  }

  function label(mask: MaskRow) {
    if (mask.name) return mask.name;
    if (mask.name_key && has(mask.name_key)) return t(mask.name_key);
    return tTool(maskToolKey(mask.type), "label");
  }

  function select(id: string) {
    selectedId = id;
    name = masks.find((mask) => mask.id === id)?.name ?? "";
  }

  function handleAiCreated(created: AiMaskCreated) {
    if (created.suggestion) suggestionIds.add(created.maskId);
    select(created.maskId);
  }

  async function move(id: string, step: number) {
    const next = masks.findIndex((mask) => mask.id === id) + step;
    if (next >= 0 && next < masks.length) {
      await unwrap(commands.maskReorder(activeSessionId, id, next));
    }
  }

  async function perform(operation: () => Promise<void>) {
    if (busy) return;
    error = undefined;
    busy = true;
    try {
      await operation();
    } catch (cause) {
      error = cause instanceof LiteRawError ? cause.ipc : normalizeError(cause);
    } finally {
      busy = false;
    }
  }
</script>

<fieldset>
  <legend>{t("common.menu.edit.mask_add")}</legend>
  {#if selected}
    <select
      aria-label={tTool("edit.mask.add_subtract", "label")}
      data-help-key="edit.mask.add_subtract"
      use:help={{ key: "edit.mask.add_subtract" }}
      bind:value={operator}
    >
      <option value="">{t("common.menu.edit.mask_add")}</option>
      {#each operators as op (op)}
        <option value={op}>{tTool(toolKeys[op], "label")}</option>
      {/each}
    </select>
  {/if}
  {#each tools as tool (tool)}
    {@const key = `edit.mask.${tool}` as const}
    <button
      type="button"
      aria-disabled={busy}
      data-help-key={key}
      use:help={{ key }}
      onclick={() => perform(async () => {
        if (selected && operator) {
          await unwrap(commands.maskComponentAdd(activeSessionId, selected.id, { ...defaults[tool], op: operator }));
        } else {
          const { maskId } = await unwrap(commands.maskCreate(activeSessionId, defaults[tool]));
          select(maskId);
        }
      })}
    >{tTool(key, "label")}</button>
  {/each}
</fieldset>

<AiMaskButtons sessionId={activeSessionId} disabled={busy} oncreated={handleAiCreated} />

<ul>
  {#each masks as mask (mask.id)}
    <li>
      <button
        type="button"
        aria-pressed={selectedId === mask.id}
        data-help-key={maskToolKey(mask.type)}
        use:help={{ key: maskToolKey(mask.type) }}
        onclick={() => select(mask.id)}
      >
        {label(mask)}
      </button>
      {#if suggestionIds.has(mask.id)}
        <span data-suggestion-badge>{t("common.mask.ai_suggestion")}</span>
      {/if}
    </li>
  {/each}
</ul>

{#if selected}
  <form onsubmit={(event) => {
    event.preventDefault();
    if (name.trim()) void perform(async () => {
      await unwrap(commands.maskRename(activeSessionId, selected.id, name.trim()));
    });
  }}>
    <label>
      {tTool(toolKeys.rename, "label")}
      <input
        type="text"
        maxlength="64"
        required
        data-help-key={toolKeys.rename}
        use:help={{ key: toolKeys.rename }}
        bind:value={name}
      />
    </label>
    <button
      type="submit"
      aria-disabled={busy}
      data-help-key={toolKeys.rename}
      use:help={{ key: toolKeys.rename }}
    >{t("common.button.save")}</button>
  </form>
  <button
    type="button"
    aria-pressed={selected.invert ?? false}
    aria-disabled={busy}
    data-help-key="edit.mask.invert"
    use:help={{ key: "edit.mask.invert" }}
    onclick={() => perform(async () => {
      await unwrap(commands.maskUpdate(activeSessionId, selected.id, { invert: !selected.invert }));
    })}
  >{tTool("edit.mask.invert", "label")}</button>
  <button
    type="button"
    aria-disabled={busy}
    data-help-key={toolKeys.duplicate}
    use:help={{ key: toolKeys.duplicate }}
    onclick={() => perform(async () => {
      const { maskId } = await unwrap(commands.maskDuplicate(activeSessionId, selected.id));
      select(maskId);
    })}
  >{tTool(toolKeys.duplicate, "label")}</button>
  {#each [-1, 1] as step (step)}
    {@const arrow = step < 0 ? "↑" : "↓"}
    <button
      type="button"
      aria-label={`${tTool(toolKeys.reorder, "label")} ${arrow}`}
      aria-disabled={busy || (step < 0 ? masks[0]?.id === selected.id : masks.at(-1)?.id === selected.id)}
      data-help-key={toolKeys.reorder}
      use:help={{ key: toolKeys.reorder }}
      onclick={() => perform(() => move(selected.id, step))}
    >{arrow}</button>
  {/each}
  <button
    type="button"
    aria-disabled={busy}
    data-help-key={toolKeys.remove}
    use:help={{ key: toolKeys.remove }}
    onclick={() => perform(async () => {
      const id = selected.id;
      await unwrap(commands.maskDelete(activeSessionId, id));
      if (selectedId === id) selectedId = null;
    })}
  >{tTool(toolKeys.remove, "label")}</button>
{/if}

{#if error}<p role="alert">{t(error.messageKey, error.params ?? undefined)}</p>{/if}
