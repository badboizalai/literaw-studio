// Pure import/export for .literaw-shortcuts.json (REQ-U09-23, AC-U09-18).
import {
  createShortcutRegistry,
  DEFAULT_SHORTCUTS,
  findConflicts,
  type Conflict,
  type KeyCombo,
} from "../../shell/registry/shortcuts";
import {
  DEFAULT_SHORTCUT_IDS,
  knownActionIds,
  type ShortcutConfig,
  type ShortcutPreset,
  type ShortcutRegistry,
} from "./overrides";

export const SHORTCUTS_FILE_EXT = ".literaw-shortcuts.json";

export type ImportResult =
  | {
      ok: true;
      config: ShortcutConfig;
      unknownActions: string[];
    }
  | {
      ok: false;
      reason: "invalid_json" | "invalid_schema" | "reserved" | "conflict";
      unknownActions: string[];
      conflicts: Conflict[];
      reserved: { actionId: string; combo: KeyCombo }[];
    };

const VALID_PRESETS: readonly ShortcutPreset[] = ["literaw", "lightroom"];
const FORBIDDEN_KEYS = new Set(["__proto__", "constructor", "prototype"]);

const isPlainObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** Serializes only `{ preset, overrides }` for `.literaw-shortcuts.json`. */
export function exportShortcuts(config: ShortcutConfig): string {
  const overrides: Record<string, KeyCombo[]> = {};
  for (const [actionId, keys] of Object.entries(config.overrides)) {
    if (FORBIDDEN_KEYS.has(actionId)) continue;
    overrides[actionId] = [...keys];
  }
  return JSON.stringify({ preset: config.preset, overrides }, null, 2);
}

/** Validates schema, drops unknown actions with a report, and rejects reserved combos or unresolved conflicts. */
export function importShortcuts(raw: string, registry: ShortcutRegistry): ImportResult {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { ok: false, reason: "invalid_json", unknownActions: [], conflicts: [], reserved: [] };
  }

  if (!isPlainObject(parsed)) {
    return { ok: false, reason: "invalid_schema", unknownActions: [], conflicts: [], reserved: [] };
  }
  const topKeys = Object.keys(parsed);
  if (
    topKeys.length !== 2 ||
    !Object.hasOwn(parsed, "preset") ||
    !Object.hasOwn(parsed, "overrides") ||
    typeof parsed.preset !== "string" ||
    !VALID_PRESETS.includes(parsed.preset as ShortcutPreset) ||
    !isPlainObject(parsed.overrides)
  ) {
    return { ok: false, reason: "invalid_schema", unknownActions: [], conflicts: [], reserved: [] };
  }

  const preset = parsed.preset as ShortcutPreset;
  const known = knownActionIds(registry);
  const cleanOverrides: Record<string, KeyCombo[]> = {};
  const unknownActions: string[] = [];

  for (const [actionId, value] of Object.entries(parsed.overrides)) {
    if (
      FORBIDDEN_KEYS.has(actionId) ||
      !Array.isArray(value) ||
      !value.every((k): k is string => typeof k === "string" && k.trim().length > 0)
    ) {
      return { ok: false, reason: "invalid_schema", unknownActions: [], conflicts: [], reserved: [] };
    }
    if (!known.has(actionId)) {
      unknownActions.push(actionId);
      continue;
    }
    cleanOverrides[actionId] = [...value];
  }

  // Probe with U01's ShortcutRegistry without mutating the live registry.
  const probe = createShortcutRegistry(String);
  for (const spec of DEFAULT_SHORTCUTS) probe.register({ ...spec, run: () => {} });
  for (const action of registry.listActions()) {
    if (DEFAULT_SHORTCUT_IDS.has(action.actionId)) continue;
    if (findConflicts([...probe.listActions(), action]).length === 0) {
      probe.register({ ...action, run: () => {} });
    }
  }

  const report = probe.applyOverrides(preset, cleanOverrides);
  if (report.reserved.length > 0) {
    return {
      ok: false,
      reason: "reserved",
      unknownActions,
      conflicts: report.conflicts,
      reserved: report.reserved,
    };
  }
  if (report.conflicts.length > 0) {
    return {
      ok: false,
      reason: "conflict",
      unknownActions,
      conflicts: report.conflicts,
      reserved: report.reserved,
    };
  }

  return {
    ok: true,
    config: { preset, overrides: cleanOverrides },
    unknownActions,
  };
}
