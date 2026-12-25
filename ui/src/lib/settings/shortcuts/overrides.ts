// Pure shortcut overrides, conflict resolution ("Replace"), presets, and reset on U01 ShortcutRegistry (SPEC-U09).
import type { ShortcutPreset } from "../../ipc/bindings";
import { isReserved } from "../../shell/registry/reserved";
import {
  createShortcutRegistry,
  DEFAULT_SHORTCUTS,
  findConflicts,
  LIGHTROOM_PRESET,
  recordCombo,
  type ApplyReport,
  type Conflict,
  type KeyCombo,
} from "../../shell/registry/shortcuts";

export { isReserved, recordCombo };
export type { Conflict, KeyCombo, ShortcutPreset };
export type ShortcutRegistry = ReturnType<typeof createShortcutRegistry>;

export interface ShortcutConfig {
  preset: ShortcutPreset;
  overrides: Record<string, KeyCombo[]>;
}

export interface SyncReport extends ApplyReport {
  /** Action IDs present in shortcuts.default.json whose module has not registered yet (kept in settings). */
  deferred: string[];
}

export type AssignResult =
  | { ok: true; config: ShortcutConfig; replaced: Conflict[]; report: SyncReport }
  | { ok: false; reason: "unknown_action"; actionId: string }
  | { ok: false; reason: "reserved"; combo: KeyCombo }
  | { ok: false; reason: "conflict"; conflicts: Conflict[] };

export interface AssignOptions {
  /** "set" replaces the action's bindings with [combo]; "add" appends combo. Default: "set". */
  mode?: "set" | "add";
  /** When true, strips the conflicting combo from other actions before applying ("Thay thế"). */
  replace?: boolean;
}

const DEFAULT_BY_ID = new Map(DEFAULT_SHORTCUTS.map((spec) => [spec.actionId, spec]));
export const DEFAULT_SHORTCUT_IDS: ReadonlySet<string> = new Set(DEFAULT_BY_ID.keys());

export function knownActionIds(registry?: ShortcutRegistry): Set<string> {
  const ids = new Set(DEFAULT_SHORTCUT_IDS);
  if (registry) {
    for (const action of registry.listActions()) ids.add(action.actionId);
  }
  return ids;
}

function ownKeys(actionId: string, preset: ShortcutPreset, fallbackKeys: readonly KeyCombo[]): KeyCombo[] {
  const base = DEFAULT_BY_ID.get(actionId)?.keys ?? fallbackKeys;
  const fromPreset = preset === "lightroom" ? (LIGHTROOM_PRESET[actionId] ?? []) : [];
  return [...base, ...fromPreset];
}

/** Applies preset + overrides to U01's registry, separating deferred default actions from truly unknown ones. */
export function syncShortcuts(registry: ShortcutRegistry, config: ShortcutConfig): SyncReport {
  const raw = registry.applyOverrides(config.preset, config.overrides);
  const deferred: string[] = [];
  const unknownActions: string[] = [];
  for (const id of raw.unknownActions) {
    if (DEFAULT_SHORTCUT_IDS.has(id)) deferred.push(id);
    else unknownActions.push(id);
  }
  return { ...raw, unknownActions, deferred };
}

/** Assigns a combo to an action, reusing U01's isReserved and findConflicts; supports "Thay thế" (replace). */
export function assignShortcut(
  registry: ShortcutRegistry,
  config: ShortcutConfig,
  actionId: string,
  combo: KeyCombo,
  options: AssignOptions = {},
): AssignResult {
  const { mode = "set", replace = false } = options;
  const current = registry.listActions();
  const target = current.find((a) => a.actionId === actionId);
  if (!target) return { ok: false, reason: "unknown_action", actionId };

  if (isReserved(combo) && !ownKeys(actionId, config.preset, target.keys).includes(combo)) {
    return { ok: false, reason: "reserved", combo };
  }

  const nextKeys =
    mode === "add" ? (target.keys.includes(combo) ? [...target.keys] : [...target.keys, combo]) : [combo];

  const candidate = current.map((a) => (a.actionId === actionId ? { ...a, keys: nextKeys } : a));
  const conflicts = findConflicts(candidate).filter((c) => c.a === actionId || c.b === actionId);

  if (conflicts.length > 0 && !replace) {
    return { ok: false, reason: "conflict", conflicts };
  }

  const nextOverrides: Record<string, KeyCombo[]> = { ...config.overrides };
  for (const clash of conflicts) {
    const otherId = clash.a === actionId ? clash.b : clash.a;
    const otherKeys = nextOverrides[otherId] ?? current.find((a) => a.actionId === otherId)?.keys ?? [];
    nextOverrides[otherId] = otherKeys.filter((k) => k !== clash.combo);
  }
  nextOverrides[actionId] = nextKeys;

  const nextConfig: ShortcutConfig = { preset: config.preset, overrides: nextOverrides };
  const report = syncShortcuts(registry, nextConfig);
  return { ok: true, config: nextConfig, replaced: conflicts, report };
}

export function removeShortcutCombo(
  registry: ShortcutRegistry,
  config: ShortcutConfig,
  actionId: string,
  combo: KeyCombo,
): ShortcutConfig {
  const target = registry.listActions().find((a) => a.actionId === actionId);
  if (!target) return config;
  const nextKeys = target.keys.filter((k) => k !== combo);
  const nextConfig: ShortcutConfig = {
    preset: config.preset,
    overrides: { ...config.overrides, [actionId]: nextKeys },
  };
  syncShortcuts(registry, nextConfig);
  return nextConfig;
}

export function clearShortcut(
  registry: ShortcutRegistry,
  config: ShortcutConfig,
  actionId: string,
): ShortcutConfig {
  const nextConfig: ShortcutConfig = {
    preset: config.preset,
    overrides: { ...config.overrides, [actionId]: [] },
  };
  syncShortcuts(registry, nextConfig);
  return nextConfig;
}

export function resetShortcut(
  registry: ShortcutRegistry,
  config: ShortcutConfig,
  actionId: string,
): { config: ShortcutConfig; report: SyncReport } {
  const nextOverrides = { ...config.overrides };
  delete nextOverrides[actionId];
  const nextConfig: ShortcutConfig = { preset: config.preset, overrides: nextOverrides };
  const report = syncShortcuts(registry, nextConfig);
  return { config: nextConfig, report };
}

export function resetAllShortcuts(registry: ShortcutRegistry): ShortcutConfig {
  const nextConfig: ShortcutConfig = { preset: "literaw", overrides: {} };
  syncShortcuts(registry, nextConfig);
  return nextConfig;
}

export function setPreset(
  registry: ShortcutRegistry,
  config: ShortcutConfig,
  preset: ShortcutPreset,
): { config: ShortcutConfig; report: SyncReport } {
  const nextConfig: ShortcutConfig = { preset, overrides: { ...config.overrides } };
  const report = syncShortcuts(registry, nextConfig);
  return { config: nextConfig, report };
}

/** Registered actions without a user override whose default/preset binding was taken by another override (REQ-U09-20). */
export function takenDefaultActions(registry: ShortcutRegistry, config: ShortcutConfig): string[] {
  const taken: string[] = [];
  for (const action of registry.listActions()) {
    if (Object.hasOwn(config.overrides, action.actionId)) continue;
    const spec = DEFAULT_BY_ID.get(action.actionId);
    if (spec) {
      const expected = (config.preset === "lightroom" ? LIGHTROOM_PRESET[action.actionId] : undefined) ?? spec.keys;
      if (expected.length > 0 && expected.some((k) => !action.keys.includes(k))) {
        taken.push(action.actionId);
      }
    } else if (action.keys.length === 0) {
      taken.push(action.actionId);
    }
  }
  return taken;
}
