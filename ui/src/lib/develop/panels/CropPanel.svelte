<!-- Crop, straighten, rotate/flip and perspective (SPEC-U03 REQ-U03-27; geometry by SPEC-P10). -->
<script lang="ts">
  import { help } from "../../help/help.action";
  import { tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import { controlFactory, type ControlDescriptor } from "../controls/ControlFactory";
  import NumericField from "../controls/NumericField.svelte";
  import Slider from "../controls/Slider.svelte";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import { fitCommitter, lockedRatio, setCropField, type CropControls, type CropRect } from "../tools/CropTool";
  import type { DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & {
    store: Pick<DevelopParamStore, "sessionId">;
    /** Absent while no canvas shows the image. */
    crop?: CropControls;
  };
  let { catalog, store, committer, crop }: Props = $props();

  // shortcut: the catalog exports no enum options yet; drop these when ParamMeta has `options`.
  const RATIOS = ["1:1", "4:5", "5:4", "3:2", "2:3", "4:3", "3:4", "16:9", "9:16"];
  const TOOLS = [["crop", "edit.crop.tool", ["Shift", "C"]], ["straighten", "edit.crop.straighten_tool", undefined]] as const;
  const FIELDS = ["x", "y", "w", "h"] as const;
  const TURNS = [
    ["edit.crop.rotate_left", 270, false, false],
    ["edit.crop.rotate_right", 90, false, false],
    ["edit.crop.flip_h", 0, true, false],
    ["edit.crop.flip_v", 0, false, true],
  ] as const;
  const PERSPECTIVE = ["v", "h", "rotate", "scale"] as const;

  const meta = (path: string) => catalog.find((m) => m.path === path)!;
  const frame = $derived(crop?.frame);
  const aspect = $derived(store.get("/geometry/crop/aspect") as string);
  const angle = $derived(controlFactory.describe(meta("/geometry/crop/angle"), { scale: "angle" }));
  // These catalog leaves have no tool key of their own.
  const perspective = $derived(PERSPECTIVE.map((leaf) => ({
    ...controlFactory.describe(meta(`/geometry/perspective/${leaf}`)),
    toolKey: `edit.crop.perspective_${leaf}` as ToolKey,
  })));
  const fields = $derived(FIELDS.map((field): { field: keyof CropRect; d: ControlDescriptor } => {
    const d = controlFactory.describe(meta(`/geometry/crop/${field}`));
    return { field, d: { ...d, toolKey: `edit.crop.${field}`, min: d.min! * 100, max: 100, step: 0.01, unit: "%" } };
  }));
  const fitting = $derived(fitCommitter(store.sessionId, committer, () => crop?.options.constrain ?? true));

  function report(e: unknown) {
    showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
  }

  async function setAspect(next: string) {
    const ratio = frame && lockedRatio(next, frame);
    try {
      if (!ratio) return committer.push("/geometry/crop/aspect", next);
      const { x, y, w, h } = await unwrap(commands.geomFitCrop(store.sessionId, ratio));
      committer.push("/geometry/crop", { aspect: next, x, y, w, h });
    } catch (e) {
      report(e);
    }
  }

  function setField(field: keyof CropRect, percent: number) {
    if (!frame) return;
    const [x, y, w, h] = FIELDS.map((f) => store.get(`/geometry/crop/${f}`) as number);
    const next = setCropField({ x, y, w, h }, field, percent / 100, {
      frame,
      angle: store.get("/geometry/crop/angle") as number,
      ratio: lockedRatio(aspect, frame),
      constrain: crop?.options.constrain ?? true,
    });
    committer.push("/geometry/crop", next, committer.begin("/geometry/crop"));
  }

  async function turn(delta: number, flipH: boolean, flipV: boolean) {
    await committer.end(""); // the core turns the crop it holds
    await unwrap(commands.geomRotate(store.sessionId, delta, flipH, flipV)).catch(report);
  }
</script>

<div class="buttons">
  {#each TOOLS as [id, key, shortcut] (id)}
    <button type="button" data-help-key={key} use:help={{ key, shortcut: shortcut && [...shortcut] }}
      aria-pressed={crop?.active === id} disabled={!frame} onclick={() => crop?.toggle(id)}>{tTool(key, "label")}</button>
  {/each}
</div>

<label>
  {tTool("edit.crop.aspect", "label")}
  <select data-help-key="edit.crop.aspect" use:help={"edit.crop.aspect"} disabled={!frame} value={aspect}
    onchange={(e) => void setAspect(e.currentTarget.value)}>
    <option value="original">{tTool("edit.crop.aspect_original", "label")}</option>
    <option value="free">{tTool("edit.crop.aspect_free", "label")}</option>
    {#each RATIOS as ratio (ratio)}<option value={ratio}>{ratio}</option>{/each}
    {#if aspect === "custom"}<option value="custom">{tTool("edit.crop.aspect_custom", "label")}</option>{/if}
  </select>
</label>

{#if crop}
  {#each [["constrain", "edit.crop.constrain"], ["grid", "edit.crop.grid_overlay"]] as const as [option, key] (option)}
    <label>
      {tTool(key, "label")}
      <input type="checkbox" data-help-key={key} use:help={key} checked={crop.options[option]}
        onchange={(e) => crop.setOption(option, e.currentTarget.checked)} />
    </label>
  {/each}
{/if}

<!-- Slider attaches `use:help` itself from `d.toolKey`. -->
<!-- eslint-disable-next-line literaw/require-help-key -->
<Slider d={angle} value={store.get(angle.path) as number} committer={fitting} />

<div class="fields">
  {#each fields as { field, d } (field)}
    <span>{tTool(d.toolKey!, "label")}</span>
    <!-- eslint-disable-next-line literaw/require-help-key -->
    <NumericField {d} value={(store.get(d.path) as number) * 100} disabled={!frame} oncommit={(v) => setField(field, v)} />
  {/each}
</div>

<div class="buttons">
  {#each TURNS as [key, delta, flipH, flipV] (key)}
    <button type="button" data-help-key={key} use:help={key} onclick={() => void turn(delta, flipH, flipV)}
      >{tTool(key, "label")}</button>
  {/each}
</div>

{#each perspective as d (d.path)}
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider {d} value={store.get(d.path) as number} committer={fitting} />
{/each}

<style>
  label {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
  }
</style>
