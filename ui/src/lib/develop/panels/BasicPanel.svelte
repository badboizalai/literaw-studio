<!-- White balance, tone, presence and Auto (SPEC-U03 REQ-U03-12, -13, -25), in manifest order. -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type WbInfo_Serialize } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import { controlFactory, type ScaleKind } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import Toggle from "../controls/Toggle.svelte";
  import type { ParamCommitter } from "../params/commit";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import { autoTone, panelManifest, resetAll, type DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & {
    store: Pick<DevelopParamStore, "sessionId">;
    committer: Pick<ParamCommitter, "reset" | "apply">;
  };
  let { catalog, store, committer }: Props = $props();

  // shortcut: the catalog exports no enum options yet; drop these when ParamMeta has `options`.
  const ENUMS: Record<string, { toolKey: ToolKey; options: string[] }> = {
    "/wb/mode": { toolKey: "edit.basic.wb_mode", options: ["as_shot", "auto", "custom", "picker"] },
    "/exposure/hl_reconstruct": { toolKey: "edit.basic.highlight_recovery", options: ["off", "clip", "opposed"] },
  };
  // SPEC-P05 §6 preset values (provisional, Q-P05-05).
  const PRESETS = [
    ["edit.wb.preset_daylight", 5500, 0],
    ["edit.wb.preset_cloudy", 6500, 10],
    ["edit.wb.preset_shade", 7500, 10],
    ["edit.wb.preset_tungsten", 2850, 0],
    ["edit.wb.preset_fluorescent", 3800, 21],
    ["edit.wb.preset_flash", 5500, 0],
  ] as const;

  const panel = panelManifest("edit.basic");
  const groups = panel.groups.map((g) => ({
    id: g.id,
    items: g.items as { path?: string; action?: string; scale?: string }[],
  }));
  const meta = (path: string) => catalog.find((m) => m.path === path)!;

  let wbInfo = $state.raw<WbInfo_Serialize>();
  const mode = $derived(store.get("/wb/mode") as string);
  $effect(() => {
    void mode; // Auto WB exists only once the core has computed it.
    unwrap(commands.devWbInfo(store.sessionId))
      .then((info) => (wbInfo = info))
      .catch((e) => showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e)));
  });
  /** What the core renders with when the mode ignores `temp_k` and `tint`. */
  const measured = $derived(
    mode === "as_shot" ? wbInfo?.asShot : mode === "auto" ? (wbInfo?.auto ?? wbInfo?.asShot) : undefined,
  );
  const temp = $derived(measured ? Math.round(measured.tempK / 50) * 50 : (store.get("/wb/temp_k") as number));
  const tint = $derived(measured ? Math.round(measured.tint) : (store.get("/wb/tint") as number));

  const custom = (tempK: number, newTint: number) =>
    committer.push("/wb", { mode: "custom", temp_k: tempK, tint: newTint });

  /** The core reads temp and tint only in custom/picker mode: an edit elsewhere switches to custom. */
  const wbCommitter: DevelopPanelProps["committer"] = {
    begin: (path) => committer.begin(path),
    end: (id) => committer.end(id),
    push(path, value, dragId) {
      if (value === null || !measured) return committer.push(path, value, dragId);
      committer.push("/wb", { mode: "custom", temp_k: temp, tint, [path.split("/")[2]]: value }, dragId);
    },
  };

  function slider(path: string, scale?: string) {
    const d = controlFactory.describe(meta(path), { scale: scale as ScaleKind | undefined });
    if (path !== "/wb/temp_k" && path !== "/wb/tint")
      return { d, value: store.get(path) as number, committer: committer as DevelopPanelProps["committer"] };
    const value = path === "/wb/temp_k" ? temp : tint;
    // Showing what was measured is not an edit: no "modified" dot.
    return { d: measured ? { ...d, default: value } : d, value, committer: wbCommitter };
  }

  function setEnum(path: string, value: string) {
    if (path === "/wb/mode" && value === "custom") custom(temp, tint);
    else committer.push(path, value);
  }
</script>

<button
  type="button"
  data-help-key="edit.panel.reset"
  use:help={"edit.panel.reset"}
  onclick={() => void committer.reset("section", panel.resetSections)}>{tTool("edit.panel.reset", "label")}</button
>
<button
  type="button"
  data-help-key="edit.panel.reset_all"
  use:help={"edit.panel.reset_all"}
  onclick={() => void resetAll(committer)}>{tTool("edit.panel.reset_all", "label")}</button
>

{#each groups as group (group.id)}
  {#each group.items as item, i (i)}
    <!-- `wb_picker` arrives with the canvas tools (T-U03-13). -->
    {#if item.action === "auto"}
      <button
        type="button"
        data-help-key="edit.basic.auto"
        use:help={"edit.basic.auto"}
        onclick={() => void autoTone(committer, store.sessionId)}>{tTool("edit.basic.auto", "label")}</button
      >
    {:else if item.path && ENUMS[item.path]}
      {@const path = item.path}
      {@const e = ENUMS[path]}
      {@const current = store.get(path)}
      <label use:help={e.toolKey}>
        {tTool(e.toolKey, "label")}
        <select data-help-key={e.toolKey} onchange={(ev) => setEnum(path, ev.currentTarget.value)}>
          {#each e.options as option (option)}
            <!-- `picker` is set by the eyedropper only. -->
            {#if option !== "picker" || current === "picker"}
              <option value={option} selected={option === current}
                >{tTool(`${e.toolKey}_${option}` as ToolKey, "label")}</option
              >
            {/if}
          {/each}
        </select>
      </label>
      {#if path === "/wb/mode"}
        <div class="presets">
          {#each PRESETS as [key, presetTemp, presetTint] (key)}
            <button type="button" data-help-key={key} use:help={key} onclick={() => custom(presetTemp, presetTint)}
              >{tTool(key, "label")}</button
            >
          {/each}
        </div>
      {/if}
    {:else if item.path && typeof meta(item.path).default === "boolean"}
      {@const d = { ...controlFactory.describe(meta(item.path)), toolKey: "edit.basic.texture_skin_protect" as const }}
      <!-- Slider and Toggle attach `use:help` themselves from `d.toolKey`. -->
      <!-- eslint-disable-next-line literaw/require-help-key -->
      <Toggle {d} value={store.get(d.path)} {committer} />
    {:else if item.path}
      {@const s = slider(item.path, item.scale)}
      <!-- eslint-disable-next-line literaw/require-help-key -->
      <Slider d={s.d} value={s.value} committer={s.committer} />
    {/if}
  {/each}
{/each}

<style>
  label {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
  }
</style>
