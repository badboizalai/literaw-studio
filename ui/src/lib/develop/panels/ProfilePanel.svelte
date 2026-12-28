<!-- Camera profile and LUT (SPEC-P04, P08); .cube/Hald import by drop or button (REQ-U03-26). -->
<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";
  import { commands, type LutRecord_Serialize, type ProfileInfo_Serialize } from "../../ipc/bindings";
  import { LiteRawError, normalizeError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";
  import { LUT_FILE, lutDropZone } from "../../shell/openPaths";
  import { controlFactory } from "../controls/ControlFactory";
  import Slider from "../controls/Slider.svelte";
  import type { ParamCommitter } from "../params/commit";
  import type { DevelopParamStore } from "../params/paramStore.svelte";
  import { panelManifest, type DevelopPanelProps } from "./register";

  type Props = DevelopPanelProps & {
    store: Pick<DevelopParamStore, "sessionId">;
    committer: Pick<ParamCommitter, "reset">;
  };
  let { catalog, store, committer }: Props = $props();

  const panel = panelManifest("edit.profile");
  const slider = (path: string, toolKey: ToolKey) => {
    const meta = catalog.find((m) => m.path === path)!;
    return { ...controlFactory.describe({ ...meta, step: meta.step ?? 1 }, { scale: "percent" }), toolKey };
  };
  const intensity = $derived(slider("/profile/intensity", "edit.profile.intensity"));
  const amount = $derived(slider("/look/amount", "edit.profile.lut_amount"));
  const profileId = $derived(store.get("/profile/id") as string);
  const lutId = $derived((store.get("/look/lut_id") as string | null) ?? "");

  let profiles = $state.raw<ProfileInfo_Serialize[]>([]);
  let luts = $state.raw<LutRecord_Serialize[]>([]);
  let errorKey = $state<"common.error.lut_invalid" | "common.error.hald_invalid">();
  let root: HTMLElement;
  let file: HTMLInputElement;

  const report = (e: unknown) => showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
  const loadLuts = async () => (luts = await unwrap(commands.lookList()));
  $effect(() => {
    unwrap(commands.devListProfiles(store.sessionId)).then((list) => (profiles = list), report);
    loadLuts().catch(report);
  });

  // Built-in names come as `edit.profile.name.x`; the locales hold them as `edit.profile.name_x`.
  const profileName = (p: ProfileInfo_Serialize) =>
    p.nameKey ? tTool(p.nameKey.replace(".name.", ".name_") as ToolKey, "label") : (p.displayName ?? String(p.id));

  async function importLut(load: () => Promise<LutRecord_Serialize>) {
    errorKey = undefined;
    try {
      const { id } = await load();
      await loadLuts();
      committer.push("/look/lut_id", id);
    } catch (e) {
      const path = e instanceof LiteRawError && e.ipc.code === "E_INVALID_ARG" ? e.ipc.params?.path : undefined;
      if (path === "lut" || path === "hald") errorKey = `common.error.${path}_invalid`;
      else report(e);
    }
  }

  async function pick() {
    const picked = file.files?.[0];
    if (!picked) return;
    const bytes = Array.from(new Uint8Array(await picked.arrayBuffer()));
    file.value = ""; // picking the same file again must fire `change`
    await importLut(() => unwrap(commands.lookImportLutBytes(bytes, picked.name, null)));
  }

  // Tauri delivers file drops as this event, with paths; the DOM never sees them.
  $effect(() => {
    const stop = listen<{ paths: string[]; position: { x: number; y: number } }>("tauri://drag-drop", ({ payload }) => {
      if (lutDropZone(payload) !== root) return;
      const path = payload.paths.find((p) => LUT_FILE.test(p))!;
      void importLut(() => unwrap(commands.lookImportLut(path, null)));
    });
    stop.catch(console.warn);
    return () => void stop.then((unlisten) => unlisten()).catch(console.warn);
  });
</script>

<div bind:this={root} data-drop="lut">
  <button
    type="button"
    data-help-key="edit.panel.reset"
    use:help={"edit.panel.reset"}
    onclick={() => void committer.reset("section", panel.resetSections)}>{tTool("edit.panel.reset", "label")}</button
  >
  <label use:help={"edit.profile.camera"}>
    {tTool("edit.profile.camera", "label")}
    <select data-help-key="edit.profile.camera" value={profileId} onchange={(e) => committer.push("/profile/id", e.currentTarget.value)}>
      {#each profiles as p (p.id)}
        <option value={String(p.id)}>{profileName(p)}</option>
      {/each}
    </select>
  </label>
  <!-- Slider attaches `use:help` itself from `d.toolKey`. -->
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider d={intensity} value={store.get(intensity.path) as number} {committer} />
  <label use:help={"edit.profile.lut"}>
    {tTool("edit.profile.lut", "label")}
    <select
      data-help-key="edit.profile.lut"
      value={lutId}
      onchange={(e) => committer.push("/look/lut_id", e.currentTarget.value || null)}>
      <option value="">{tTool("edit.profile.lut_remove", "label")}</option>
      {#each luts as lut (lut.id)}
        <option value={lut.id}>{lut.name}</option>
      {/each}
      {#if lutId && !luts.some((l) => l.id === lutId)}
        <option value={lutId}>{tTool("edit.profile.lut_missing", "label")}</option>
      {/if}
    </select>
  </label>
  <!-- eslint-disable-next-line literaw/require-help-key -->
  <Slider d={amount} value={store.get(amount.path) as number} {committer} />
  <button
    type="button"
    data-help-key="edit.profile.lut_import"
    use:help={"edit.profile.lut_import"}
    onclick={() => file.click()}>{tTool("edit.profile.lut_import", "label")}</button
  >
  <input bind:this={file} data-help-key="edit.profile.lut_import" type="file" accept=".cube,.png,.tif,.tiff" hidden onchange={() => void pick()} />
  {#if errorKey}<p role="alert">{t(errorKey)}</p>{/if}
</div>

<style>
  label {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
</style>
