// Shell store (SPEC-U01 REQ-U01-05, -07, -08): level + module, persisted in `settings.ui`,
// and the "hidden edits" count derived from the sparse params of the open image.
import { commands, events, type DevParamsChanged, type GetParamsResp } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";
import type { ModuleId, PanelRegistry, UiLevel } from "../registry/panels";

const LEVELS: readonly UiLevel[] = ["oneclick", "basic", "advanced"];
const REGIONS = ["left", "right"] as const;

export interface ShellDeps {
  /** Reads `settings.ui` ({level, module}). */
  load(): Promise<{ level?: string; module?: string }>;
  /** Writes a `settings.ui` merge patch. */
  save(patch: { level?: UiLevel; module?: ModuleId }): Promise<unknown>;
  getParams(sessionId: string): Promise<Pick<GetParamsResp, "params">>;
  onParamsChanged(handler: (e: DevParamsChanged) => void): Promise<() => void>;
}

export const ipcShellDeps: ShellDeps = {
  load: async () => (await unwrap(commands.settingsGet())).ui as { level?: string; module?: string },
  save: (ui) => unwrap(commands.settingsSet({ ui })),
  getParams: (sessionId) => unwrap(commands.devGetParams(sessionId)),
  onParamsChanged: (handler) => events.devParamsChanged.listen((e) => handler(e.payload)),
};

/** Leaf JSON Pointers of a sparse params object; arrays are leaves. */
export function leafPaths(value: unknown, prefix = ""): string[] {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return prefix ? [prefix] : [];
  return Object.entries(value).flatMap(([k, v]) => leafPaths(v, `${prefix}/${k}`));
}

const covers = (panelPath: string, leaf: string) => leaf === panelPath || leaf.startsWith(`${panelPath}/`);

export class ShellStore {
  level = $state<UiLevel>("basic");
  module = $state<ModuleId>("library");
  /** Leaves of the open image that differ from the default. */
  #leaves = $state<string[]>([]);
  #sessionId: string | null = null;

  constructor(
    private readonly registry: PanelRegistry,
    private readonly deps: ShellDeps = ipcShellDeps,
  ) {}

  #panels(level: UiLevel) {
    return REGIONS.flatMap((r) => this.registry.visible(this.module, level, r));
  }

  /** Panels of the current module with a non-default param that the current level hides. */
  hiddenPanels = $derived.by(() => {
    const now = this.#panels(this.level).map((d) => d.id);
    return LEVELS.flatMap((level) => this.#panels(level))
      .filter((d, i, all) => all.findIndex((o) => o.id === d.id) === i)
      .filter((d) => !now.includes(d.id) && d.paramPaths.some((p) => this.#leaves.some((leaf) => covers(p, leaf))));
  });

  /** Number of hidden panels that hold edits (REQ-U01-07). */
  hiddenEdits = $derived(this.hiddenPanels.length);

  /** Lowest level that shows every hidden panel, or undefined if none does. */
  revealTarget = $derived.by(() => {
    const ids = this.hiddenPanels.map((d) => d.id);
    return LEVELS.find((level) => {
      const shown = this.#panels(level).map((d) => d.id);
      return ids.every((id) => shown.includes(id));
    });
  });

  /** Applies `settings.ui`; missing or unknown values keep the defaults (first run is `basic`). */
  async init(): Promise<void> {
    const ui = await this.deps.load();
    if (LEVELS.includes(ui.level as UiLevel)) this.level = ui.level as UiLevel;
    if (["library", "edit", "retouch", "effects", "export"].includes(ui.module ?? "")) this.module = ui.module as ModuleId;
  }

  /** Shows the new level at once; the write to settings follows. Never touches params. */
  async setLevel(level: UiLevel): Promise<void> {
    if (level === this.level) return;
    this.level = level;
    await this.deps.save({ level });
  }

  async setModule(module: ModuleId): Promise<void> {
    if (module === this.module) return;
    this.module = module;
    await this.deps.save({ module });
  }

  /** Click on the hidden-edits dot: the lowest level that shows those controls. */
  async revealLevel(): Promise<void> {
    if (this.revealTarget) await this.setLevel(this.revealTarget);
  }

  /** Follows the params of `sessionId`; returns the unsubscribe function. */
  async watchParams(sessionId: string | null): Promise<() => void> {
    this.#sessionId = sessionId;
    if (sessionId === null) {
      this.#leaves = [];
      return () => {};
    }
    const unlisten = await this.deps.onParamsChanged((e) => {
      if (e.sessionId === this.#sessionId) void this.#refresh();
    });
    await this.#refresh();
    return unlisten;
  }

  async #refresh(): Promise<void> {
    const id = this.#sessionId;
    if (id === null) return;
    const { params } = await this.deps.getParams(id);
    if (id === this.#sessionId) this.#leaves = leafPaths(params);
  }
}
