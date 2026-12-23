// `ParamMeta` → control descriptor (SPEC-U03 contracts/control-mapping.md §1). Pure functions.
import type { ParamMeta } from "../../ipc/bindings";
import type { ToolKey } from "../../i18n/keys.gen";
import type { UiLevel } from "../../shell/registry/panels";

export type ControlKind = "slider" | "toggle" | "segmented" | "select" | "curve" | "wheel" | "resource";
export type ScaleKind = "linear" | "mired" | "percent" | "angle";
export type ParamKind = "int" | "float" | "bool" | "enum" | "string" | "points" | "array";

/** The P02 contract lists these, but the generated `ParamMeta` does not export them yet. */
export type FactoryMeta = ParamMeta & {
  kind?: ParamKind;
  options?: unknown[] | null;
  defaultRgb?: unknown;
};

export interface ControlDescriptor {
  kind: ControlKind;
  path: string;
  /** null: catalog leaf without its own tool key (e.g. `/geometry/crop/x`). */
  toolKey: ToolKey | null;
  minLevel: UiLevel;
  scale: ScaleKind;
  min?: number;
  max?: number;
  step?: number;
  default: unknown;
  defaultRgb?: unknown;
  neutral: unknown;
  unit?: string;
  options?: unknown[];
  bipolar: boolean;
}

function inferKind(meta: FactoryMeta): ParamKind {
  if (typeof meta.default === "boolean") return "bool";
  if (typeof meta.default === "number") return "float";
  if (Array.isArray(meta.default)) return "array";
  // A string default may be an enum or a resource id; without `options` the two look alike.
  return "enum";
}

function controlKind(meta: FactoryMeta): ControlKind {
  const kind = meta.kind ?? inferKind(meta);
  if (kind === "float" || kind === "int") {
    if (meta.min == null || meta.max == null || meta.step == null)
      throw new Error(`${meta.path}: numeric parameter without min/max/step`);
    return "slider";
  }
  if (kind === "bool") return "toggle";
  if (kind === "points") return "curve";
  if (kind === "string") return "resource";
  if (kind === "enum" && meta.options?.length) return meta.options.length <= 4 ? "segmented" : "select";
  throw new Error(`${meta.path}: no control for kind "${kind}" (options missing?)`);
}

export const controlFactory = {
  /** `override` comes from the panel manifest (`widget`, `scale`). */
  describe(meta: FactoryMeta, override: { kind?: ControlKind; scale?: ScaleKind } = {}): ControlDescriptor {
    const { min, max, neutral } = meta;
    return {
      kind: override.kind ?? controlKind(meta),
      path: meta.path,
      toolKey: meta.i18n as ToolKey | null,
      minLevel: meta.tier as UiLevel,
      scale: override.scale ?? "linear",
      min: min ?? undefined,
      max: max ?? undefined,
      step: meta.step ?? undefined,
      default: meta.default,
      defaultRgb: meta.defaultRgb,
      neutral,
      unit: meta.unit ?? undefined,
      options: meta.options ?? undefined,
      bipolar: min != null && max != null && typeof neutral === "number" && min < neutral && neutral < max,
    };
  },

  /** An {h,s,l} group is one wheel control. */
  describeWheel(groupPath: string, metas: FactoryMeta[], toolKey: ToolKey): ControlDescriptor {
    const levels: UiLevel[] = ["oneclick", "basic", "advanced"];
    const byLeaf = (field: "default" | "neutral") =>
      Object.fromEntries(metas.map((m) => [m.path.slice(groupPath.length + 1), m[field]]));
    return {
      kind: "wheel",
      path: groupPath,
      toolKey,
      minLevel: levels.find((l) => metas.some((m) => m.tier === l)) ?? "advanced",
      scale: "linear",
      default: byLeaf("default"),
      neutral: byLeaf("neutral"),
      bipolar: false,
    };
  },
};
