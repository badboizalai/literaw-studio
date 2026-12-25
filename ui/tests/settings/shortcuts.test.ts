// TC-UNIT-SET-006, TC-UNIT-SET-007, TC-UNIT-SET-008: pure shortcuts overrides, conflicts, presets, import/export (AC-U09-16, -17, -18).
import { describe, expect, it } from "vitest";
import lightroomContract from "../../../specs/features/SPEC-U09-settings-gpu-cache-shortcuts/contracts/shortcuts.lightroom.json";
import {
  assignShortcut,
  clearShortcut,
  removeShortcutCombo,
  resetAllShortcuts,
  resetShortcut,
  setPreset,
  syncShortcuts,
  takenDefaultActions,
  type ShortcutConfig,
} from "../../src/lib/settings/shortcuts/overrides";
import { exportShortcuts, importShortcuts } from "../../src/lib/settings/shortcuts/io";
import {
  createShortcutRegistry,
  DEFAULT_SHORTCUTS,
  findConflicts,
  LIGHTROOM_PRESET,
  recordCombo,
} from "../../src/lib/shell/registry/shortcuts";

const setup = (subset?: readonly string[]) => {
  const reg = createShortcutRegistry(String);
  const specs = subset ? DEFAULT_SHORTCUTS.filter((s) => subset.includes(s.actionId)) : DEFAULT_SHORTCUTS;
  for (const spec of specs) reg.register({ ...spec, run: () => {} });
  const keys = (id: string) => reg.listActions().find((a) => a.actionId === id)?.keys;
  return { reg, keys };
};

const press = (code: string, init: KeyboardEventInit & { keyCode?: number } = {}) =>
  new KeyboardEvent("keydown", { code, cancelable: true, ...init });

const emptyConfig = (): ShortcutConfig => ({ preset: "literaw", overrides: {} });

describe("TC-UNIT-SET-006 preset, overrides, reset, deferred actions", () => {
  it("TC-UNIT-SET-006 every actionId in lightroom preset exists in shortcuts.default.json", () => {
    const defaultIds = new Set(DEFAULT_SHORTCUTS.map((s) => s.actionId));
    for (const action of lightroomContract.actions) {
      expect(defaultIds.has(action.actionId)).toBe(true);
    }
    for (const actionId of Object.keys(LIGHTROOM_PRESET)) {
      expect(defaultIds.has(actionId)).toBe(true);
    }
  });

  it("TC-UNIT-SET-006 switches to lightroom preset, adds Ctrl+Alt+KeyZ to edit.undo, resets one and all", () => {
    const { reg, keys } = setup();
    const { config: lrConfig, report } = setPreset(reg, emptyConfig(), "lightroom");
    expect(report.conflicts).toEqual([]);
    expect(keys("shell.module_library")).toEqual(["KeyG"]);
    expect(keys("shell.module_edit")).toEqual(["KeyD"]);
    expect(keys("file.export")).toEqual(["Ctrl+Shift+KeyE"]);
    expect(keys("batch.autosync.toggle")).toEqual(["Ctrl+Alt+Shift+KeyA"]);
    expect(reg.conflicts()).toEqual([]);

    const added = assignShortcut(reg, lrConfig, "edit.undo", "Ctrl+Alt+KeyZ", { mode: "add" });
    expect(added.ok).toBe(true);
    if (!added.ok) return;
    expect(added.config.overrides["edit.undo"]).toEqual(["Ctrl+KeyZ", "Ctrl+Alt+KeyZ"]);
    expect(keys("edit.undo")).toEqual(["Ctrl+KeyZ", "Ctrl+Alt+KeyZ"]);

    const removed = removeShortcutCombo(reg, added.config, "edit.undo", "Ctrl+Alt+KeyZ");
    expect(keys("edit.undo")).toEqual(["Ctrl+KeyZ"]);

    const cleared = clearShortcut(reg, removed, "edit.undo");
    expect(cleared.overrides["edit.undo"]).toEqual([]);
    expect(keys("edit.undo")).toEqual([]);

    const oneReset = resetShortcut(reg, cleared, "edit.undo");
    expect(oneReset.config.overrides["edit.undo"]).toBeUndefined();
    expect(keys("edit.undo")).toEqual(["Ctrl+KeyZ"]);

    const allReset = resetAllShortcuts(reg);
    expect(allReset).toEqual({ preset: "literaw", overrides: {} });
    expect(keys("shell.module_library")).toEqual(["Ctrl+Alt+Digit1"]);
    expect(keys("edit.undo")).toEqual(["Ctrl+KeyZ"]);
  });

  it("TC-UNIT-SET-006 preserves deferred overrides for unregistered default actions and applies once registered", () => {
    const { reg, keys } = setup(["edit.undo", "edit.sync"]);
    const cfg: ShortcutConfig = {
      preset: "literaw",
      overrides: {
        "edit.undo": ["Ctrl+Alt+KeyZ"],
        "library.flag_pick": ["KeyK"],
        "unknown.action": ["KeyQ"],
      },
    };
    const report1 = syncShortcuts(reg, cfg);
    expect(report1.deferred).toEqual(["library.flag_pick"]);
    expect(report1.unknownActions).toEqual(["unknown.action"]);
    expect(keys("edit.undo")).toEqual(["Ctrl+Alt+KeyZ"]);

    // Modifying another action keeps the deferred override intact in config.
    const assigned = assignShortcut(reg, cfg, "edit.sync", "Ctrl+Alt+KeyS");
    expect(assigned.ok).toBe(true);
    if (!assigned.ok) return;
    expect(assigned.config.overrides["library.flag_pick"]).toEqual(["KeyK"]);

    // Once the library module registers library.flag_pick, syncing applies its deferred override.
    const pickSpec = DEFAULT_SHORTCUTS.find((s) => s.actionId === "library.flag_pick")!;
    reg.register({ ...pickSpec, run: () => {} });
    const report2 = syncShortcuts(reg, assigned.config);
    expect(report2.deferred).toEqual([]);
    expect(keys("library.flag_pick")).toEqual(["KeyK"]);
  });

  it("TC-UNIT-SET-006 flags actions whose default keys were taken by a user override", () => {
    const { reg, keys } = setup(["edit.undo", "edit.sync"]);
    const assigned = assignShortcut(reg, emptyConfig(), "edit.sync", "KeyH");
    expect(assigned.ok).toBe(true);
    if (!assigned.ok) return;

    reg.register({ actionId: "new.hand", keys: ["KeyH"], scope: "edit", toolKey: "x", run: () => {} });
    expect(keys("new.hand")).toEqual([]);
    expect(takenDefaultActions(reg, assigned.config)).toEqual(["new.hand"]);
  });
});

describe("TC-UNIT-SET-007 conflicts, Replace vs Cancel, reserved keys, IME", () => {
  it("TC-UNIT-SET-007 detects conflict on Ctrl+Shift+KeyS, Cancel keeps unchanged, Replace clears edit.sync with 0 conflicts", () => {
    const { reg, keys } = setup();
    const cfg = emptyConfig();

    // Attempt to assign Ctrl+Shift+KeyS (owned by edit.sync) to edit.auto without replace -> conflict.
    const clash = assignShortcut(reg, cfg, "edit.auto", "Ctrl+Shift+KeyS");
    expect(clash.ok).toBe(false);
    if (clash.ok || clash.reason !== "conflict") return;
    expect(clash.conflicts).toHaveLength(1);
    expect(clash.conflicts[0].combo).toBe("Ctrl+Shift+KeyS");
    expect([clash.conflicts[0].a, clash.conflicts[0].b].sort()).toEqual(["edit.auto", "edit.sync"]);
    // Cancel: state is unchanged.
    expect(keys("edit.sync")).toEqual(["Ctrl+Shift+KeyS"]);
    expect(keys("edit.auto")).toEqual(["Ctrl+KeyU"]);

    // Replace: edit.sync loses the binding, edit.auto gets it, 0 conflicts.
    const replaced = assignShortcut(reg, cfg, "edit.auto", "Ctrl+Shift+KeyS", { replace: true });
    expect(replaced.ok).toBe(true);
    if (!replaced.ok) return;
    expect(replaced.replaced).toHaveLength(1);
    expect(keys("edit.auto")).toEqual(["Ctrl+Shift+KeyS"]);
    expect(keys("edit.sync")).toEqual([]);
    expect(replaced.config.overrides["edit.sync"]).toEqual([]);
    expect(replaced.config.overrides["edit.auto"]).toEqual(["Ctrl+Shift+KeyS"]);
    expect(reg.conflicts()).toEqual([]);
    expect(findConflicts(reg.listActions())).toEqual([]);
  });

  it.each(["Escape", "Alt+F4", "ShiftLeft", "Ctrl+Shift", "Ctrl+Comma", "Meta+KeyK"])(
    "TC-UNIT-SET-007 rejects reserved or modifier-only combo %s",
    (combo) => {
      const { reg, keys } = setup();
      const res = assignShortcut(reg, emptyConfig(), "edit.auto", combo);
      expect(res).toEqual({ ok: false, reason: "reserved", combo });
      expect(keys("edit.auto")).toEqual(["Ctrl+KeyU"]);
    },
  );

  it("TC-UNIT-SET-007 ignores IME composing events (Telex/VNI) when recording", () => {
    expect(recordCombo(press("KeyA"), true)).toBeNull();
    expect(recordCombo(press("KeyA", { isComposing: true }), false)).toBeNull();
    expect(recordCombo(press("KeyA", { keyCode: 229 }), false)).toBeNull();
    expect(recordCombo(press("ShiftLeft", { shiftKey: true }), false)).toBeNull();
    expect(recordCombo(press("KeyZ", { ctrlKey: true, altKey: true }), false)).toBe("Ctrl+Alt+KeyZ");
  });
});

describe("TC-UNIT-SET-008 import and export .literaw-shortcuts.json", () => {
  it("TC-UNIT-SET-008 drops unknown action with report and rejects file with unresolved conflict", () => {
    const { reg, keys } = setup();
    const beforeUndo = keys("edit.undo");

    // File with 1 unknown action AND 1 conflict (edit.auto taking edit.sync's Ctrl+Shift+KeyS).
    const conflictingJson = JSON.stringify({
      preset: "literaw",
      overrides: {
        "no.such.action": ["KeyQ"],
        "edit.auto": ["Ctrl+Shift+KeyS"],
      },
    });
    const rejected = importShortcuts(conflictingJson, reg);
    expect(rejected.ok).toBe(false);
    if (rejected.ok) return;
    expect(rejected.reason).toBe("conflict");
    expect(rejected.unknownActions).toEqual(["no.such.action"]);
    expect(rejected.conflicts).toHaveLength(1);
    expect(rejected.conflicts[0].combo).toBe("Ctrl+Shift+KeyS");
    // Registry was not mutated on failed import.
    expect(keys("edit.undo")).toEqual(beforeUndo);
    expect(keys("edit.auto")).toEqual(["Ctrl+KeyU"]);

    // File with 1 unknown action and valid overrides -> accepted, unknown action dropped and reported.
    const partialJson = JSON.stringify({
      preset: "lightroom",
      overrides: {
        "no.such.action": ["KeyQ"],
        "edit.undo": ["Ctrl+KeyZ", "Ctrl+Alt+KeyZ"],
      },
    });
    const accepted = importShortcuts(partialJson, reg);
    expect(accepted.ok).toBe(true);
    if (!accepted.ok) return;
    expect(accepted.unknownActions).toEqual(["no.such.action"]);
    expect(accepted.config).toEqual({
      preset: "lightroom",
      overrides: { "edit.undo": ["Ctrl+KeyZ", "Ctrl+Alt+KeyZ"] },
    });
  });

  it("TC-UNIT-SET-008 export then import round-trips preset and overrides identically", () => {
    const { reg } = setup();
    const original: ShortcutConfig = {
      preset: "lightroom",
      overrides: {
        "edit.undo": ["Ctrl+KeyZ", "Ctrl+Alt+KeyZ"],
        "edit.sync": [],
      },
    };
    const json = exportShortcuts(original);
    const parsed = JSON.parse(json) as Record<string, unknown>;
    expect(Object.keys(parsed).sort()).toEqual(["overrides", "preset"]);

    const imported = importShortcuts(json, reg);
    expect(imported).toEqual({ ok: true, config: original, unknownActions: [] });
  });

  it("TC-UNIT-SET-008 rejects invalid JSON, bad schema, extra fields, and reserved combos", () => {
    const { reg } = setup();
    expect(importShortcuts("{not json", reg).ok).toBe(false);
    expect(importShortcuts(JSON.stringify({ preset: "other", overrides: {} }), reg)).toMatchObject({
      ok: false,
      reason: "invalid_schema",
    });
    expect(importShortcuts(JSON.stringify({ preset: "literaw", overrides: {}, extra: 1 }), reg)).toMatchObject({
      ok: false,
      reason: "invalid_schema",
    });
    expect(importShortcuts(JSON.stringify({ preset: "literaw", overrides: { "edit.undo": [123] } }), reg)).toMatchObject(
      { ok: false, reason: "invalid_schema" },
    );
    expect(
      importShortcuts(JSON.stringify({ preset: "literaw", overrides: { "edit.auto": ["Escape"] } }), reg),
    ).toMatchObject({
      ok: false,
      reason: "reserved",
      reserved: [{ actionId: "edit.auto", combo: "Escape" }],
    });
  });
});
