import { describe, expect, it, vi } from "vitest";
import lightroom from "../../../specs/features/SPEC-U09-settings-gpu-cache-shortcuts/contracts/shortcuts.lightroom.json";
import { isReserved, RESERVED_COMBOS } from "../../src/lib/shell/registry/reserved";
import {
  createShortcutRegistry,
  DEFAULT_SHORTCUTS,
  findConflicts,
  LIGHTROOM_PRESET,
  recordCombo,
} from "../../src/lib/shell/registry/shortcuts";

const setup = () => {
  const reg = createShortcutRegistry(String);
  const calls: string[] = [];
  for (const spec of DEFAULT_SHORTCUTS) reg.register({ ...spec, run: () => void calls.push(spec.actionId) });
  const keys = (id: string) => reg.listActions().find((a) => a.actionId === id)?.keys;
  return { reg, calls, keys };
};
const press = (code: string, init: KeyboardEventInit & { keyCode?: number } = {}) =>
  new KeyboardEvent("keydown", { code, cancelable: true, ...init });
const idle = { module: "library" as const, inTextInput: false, composing: false };
const OK = { conflicts: [], reserved: [], unknownActions: [] };

// TC-UNIT-SHELL-016: applyOverrides (AC-U01-22, REQ-U01-10, -28, -29).
describe("TC-UNIT-SHELL-016 applyOverrides", () => {
  it("bộ preset và phím dành riêng khớp contract U09", () => {
    expect(LIGHTROOM_PRESET).toEqual(Object.fromEntries(lightroom.actions.map((a) => [a.actionId, a.keys])));
    expect(RESERVED_COMBOS).toEqual(lightroom.reserved);
  });

  it("bảng hiệu lực = nền ⊕ preset ⊕ ghi đè; [] gỡ phím; dispatch và list theo bảng mới", () => {
    const { reg, calls, keys } = setup();
    const report = reg.applyOverrides("lightroom", { "edit.sync": ["Ctrl+Alt+KeyS"], "library.flag_pick": [] });
    expect(report).toEqual(OK);
    expect(keys("edit.sync")).toEqual(["Ctrl+Alt+KeyS"]);
    expect(keys("library.flag_pick")).toEqual([]);
    expect(keys("shell.module_library")).toEqual(["KeyG"]);
    expect(keys("edit.undo")).toEqual(["Ctrl+KeyZ"]);
    expect(findConflicts(reg.listActions())).toEqual([]);
    expect(reg.conflicts()).toEqual([]);
    expect(reg.list("vi").find((a) => a.actionId === "edit.sync")?.keys).toEqual(["Ctrl+Alt+KeyS"]);
    expect(reg.dispatch(press("KeyP"), idle)).toBe(false);
    expect(reg.dispatch(press("KeyG"), idle)).toBe(true);
    expect(calls).toEqual(["shell.module_library"]);

    reg.applyOverrides("literaw", {});
    expect(keys("shell.module_library")).toEqual(["Ctrl+Alt+Digit1"]);
    expect(keys("library.flag_pick")).toEqual(["KeyP"]);
  });

  it.each([
    ["global với global", "edit.sync", "Ctrl+KeyZ", "edit.undo"],
    ["module với global", "library.flag_pick", "Ctrl+KeyZ", "edit.undo"],
    ["global với module", "edit.sync", "KeyX", "library.flag_reject"],
  ])("ghi đè trùng tổ hợp (%s) bị từ chối", (_, actionId, combo, other) => {
    const { reg, keys } = setup();
    const before = keys(actionId);
    const { conflicts } = reg.applyOverrides("literaw", { [actionId]: [combo] });
    expect(conflicts).toHaveLength(1);
    expect(conflicts[0].combo).toBe(combo);
    expect([conflicts[0].a, conflicts[0].b].sort()).toEqual([actionId, other].sort());
    expect(keys(actionId)).toEqual(before);
    expect(findConflicts(reg.listActions())).toEqual([]);
  });

  it("đổi chéo phím giữa hai hành động được chấp nhận; từ chối dây chuyền không để lại cặp trùng", () => {
    const swap = setup();
    expect(swap.reg.applyOverrides("literaw", { "edit.undo": ["Ctrl+Shift+KeyS"], "edit.sync": ["Ctrl+KeyZ"] })).toEqual(OK);
    expect(swap.keys("edit.sync")).toEqual(["Ctrl+KeyZ"]);

    // undo bị từ chối (trùng Ctrl+E) → giữ Ctrl+Z → sync không được lấy Ctrl+Z nữa.
    const chain = setup();
    const { conflicts } = chain.reg.applyOverrides("literaw", { "edit.undo": ["Ctrl+KeyE"], "edit.sync": ["Ctrl+KeyZ"] });
    expect(conflicts.map((c) => c.combo)).toEqual(["Ctrl+KeyE", "Ctrl+KeyZ"]);
    expect(chain.keys("edit.undo")).toEqual(["Ctrl+KeyZ"]);
    expect(chain.keys("edit.sync")).toEqual(["Ctrl+Shift+KeyS"]);
  });

  it.each([
    "Escape",
    "F1",
    "F6",
    "Shift+F6",
    "Alt+F4",
    "Ctrl+Alt+Delete",
    "Ctrl+Comma",
    "Meta+KeyK",
    "Ctrl+Meta+KeyK",
    "Ctrl+ShiftLeft",
    "AltRight",
    "Ctrl+Shift",
  ])("phím dành riêng %s bị từ chối", (combo) => {
    const { reg, keys } = setup();
    const report = reg.applyOverrides("literaw", { "edit.sync": ["Ctrl+Alt+KeyS", combo] });
    expect(isReserved(combo)).toBe(true);
    expect(report.reserved).toEqual([{ actionId: "edit.sync", combo }]);
    expect(keys("edit.sync")).toEqual(["Ctrl+Shift+KeyS"]);
  });

  it("chủ sở hữu mặc định được giữ phím dành riêng của mình", () => {
    const { reg, keys } = setup();
    expect(reg.applyOverrides("literaw", { "settings.open": ["Ctrl+Comma", "Ctrl+Alt+KeyP"] })).toEqual(OK);
    expect(keys("settings.open")).toEqual(["Ctrl+Comma", "Ctrl+Alt+KeyP"]);
  });

  it("actionId lạ bị bỏ, kể cả tên trùng prototype", () => {
    const { reg } = setup();
    const overrides = { "no.such": ["KeyQ"], toString: ["KeyQ"] };
    expect(reg.applyOverrides("literaw", overrides)).toEqual({ ...OK, unknownActions: ["no.such", "toString"] });
  });

  it("hành động đăng ký sau có phím mặc định đụng ghi đè thì không được gán phím", () => {
    const { reg, keys } = setup();
    reg.applyOverrides("literaw", { "edit.sync": ["KeyH"] });
    reg.register({ actionId: "new.hand", keys: ["KeyH"], scope: "edit", toolKey: "x", run: () => {} });
    expect(keys("new.hand")).toEqual([]);
    expect(keys("edit.sync")).toEqual(["KeyH"]);
    expect(reg.conflicts()).toEqual([]);
  });

  it("preset thắng phím nền trùng với nó", () => {
    const { reg, keys } = setup();
    reg.register({ actionId: "x.dee", keys: ["KeyD", "KeyQ"], scope: "edit", toolKey: "x", run: () => {} });
    expect(reg.applyOverrides("lightroom", {})).toEqual(OK);
    expect(keys("x.dee")).toEqual(["KeyQ"]);
    expect(findConflicts(reg.listActions())).toEqual([]);
  });

  it("resetAction và onChange; listActions trả bản sao", () => {
    const { reg, keys } = setup();
    const cb = vi.fn();
    const off = reg.onChange(cb);
    reg.applyOverrides("literaw", { "edit.sync": ["KeyH"], "edit.undo": [] });
    reg.resetAction("edit.sync");
    expect(keys("edit.sync")).toEqual(["Ctrl+Shift+KeyS"]);
    expect(keys("edit.undo")).toEqual([]);
    expect(cb).toHaveBeenCalledTimes(2);
    off();
    reg.resetAction("edit.undo");
    expect(cb).toHaveBeenCalledTimes(2);
    reg.listActions()[0].keys.push("KeyQ");
    expect(reg.listActions()[0].keys).toEqual(["Ctrl+KeyZ"]);
  });

  it("bộ ghi phím bỏ qua khi IME đang soạn và khi chỉ có phím bổ trợ", () => {
    expect(recordCombo(press("KeyS", { ctrlKey: true, altKey: true }), false)).toBe("Ctrl+Alt+KeyS");
    expect(recordCombo(press("KeyS"), true)).toBeNull();
    expect(recordCombo(press("KeyS", { isComposing: true }), false)).toBeNull();
    expect(recordCombo(press("KeyS", { keyCode: 229 }), false)).toBeNull();
    expect(recordCombo(press("ControlLeft", { ctrlKey: true }), false)).toBeNull();
  });
});
