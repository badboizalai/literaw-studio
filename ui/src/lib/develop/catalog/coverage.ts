// Manifest ↔ catalog coverage (REQ-U03-02) and control levels (REQ-U03-03).
import type { ParamMeta, SourceKind } from "../../ipc/bindings";
import type { UiLevel } from "../../shell/registry/panels";

export type ManifestItem =
  | { path: string; widget?: string; scale?: string }
  | { wheel: string; paths: string[]; toolKey: string }
  | { action: string; toolKey: string; paths?: string[] };

/** Shape of `manifest.develop.json` (contracts/devui_types.ts `PanelManifest`). */
export interface PanelManifest {
  version: number;
  module: string;
  panels: {
    id: string;
    toolKey: string;
    resetSections: string[];
    groups: { id: string; titleKey?: string; items: ManifestItem[] }[];
  }[];
  ownedElsewhere: { prefix: string; owner: string }[];
}

export interface CoverageReport {
  missing: string[];
  extra: string[];
  duplicate: string[];
}

/** One entry per control: its id and the catalog paths it writes. */
function controls(m: PanelManifest): { id: string; paths: string[] }[] {
  return m.panels
    .flatMap((p) => p.groups.flatMap((g) => g.items))
    .map((item) => {
      if ("path" in item) return { id: item.path, paths: [item.path] };
      if ("wheel" in item) return { id: item.wheel, paths: item.paths };
      return { id: item.action, paths: item.paths ?? [] };
    });
}

/** `catalog` is already the one for `_source`; the argument follows the contract signature. */
// eslint-disable-next-line @typescript-eslint/no-unused-vars
export function checkCoverage(m: PanelManifest, catalog: ParamMeta[], _source: SourceKind): CoverageReport {
  const used = controls(m).flatMap((c) => c.paths);
  const unique = [...new Set(used)];
  const known = new Set(catalog.map((c) => c.path));
  const owned = (path: string) =>
    m.ownedElsewhere.some((o) => path === o.prefix || path.startsWith(`${o.prefix}/`));
  return {
    missing: catalog
      .filter((c) => c.i18n !== null && !owned(c.path) && !unique.includes(c.path))
      .map((c) => c.path),
    extra: unique.filter((path) => !known.has(path)),
    duplicate: unique.filter((path) => owned(path) || used.indexOf(path) !== used.lastIndexOf(path)),
  };
}

const LEVELS: readonly UiLevel[] = ["oneclick", "basic", "advanced"];

/** `minLevel` per control id = `ParamMeta.tier`; a multi-path control takes its lowest tier. */
export function controlLevels(m: PanelManifest, catalog: ParamMeta[]): Map<string, UiLevel> {
  const tier = new Map(catalog.map((c) => [c.path, c.tier as UiLevel]));
  const out = new Map<string, UiLevel>();
  for (const { id, paths } of controls(m)) {
    const level = LEVELS.find((l) => paths.some((p) => tier.get(p) === l));
    if (level) out.set(id, level);
  }
  return out;
}
