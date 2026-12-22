import { describe, expect, it, vi } from "vitest";
import contract from "../../../specs/features/SPEC-U01-app-shell-modes/contracts/shortcuts.default.json";
import {
  createShortcutRegistry,
  DEFAULT_SHORTCUTS,
  findConflicts,
  isTextInput,
  type DispatchContext,
  type ShortcutSpec,
} from "../../src/lib/shell/registry/shortcuts";

const setup = () => {
  const reg = createShortcutRegistry((toolKey, locale) => `${locale}:${toolKey}`);
  const calls: string[] = [];
  for (const spec of DEFAULT_SHORTCUTS) reg.register({ ...spec, run: () => void calls.push(spec.actionId) });
  return { reg, calls };
};
const key = (code: string, init: KeyboardEventInit & { keyCode?: number; modifierAltGraph?: boolean } = {}) =>
  new KeyboardEvent("keydown", { code, cancelable: true, ...init });
const idle: DispatchContext = { module: "library", inTextInput: false, composing: false };
const typing: DispatchContext = { ...idle, inTextInput: true };

// TC-UNIT-SHELL-006: kiểm xung đột phím tắt (AC-U01-08, REQ-U01-10).
describe("TC-UNIT-SHELL-006 xung đột", () => {
  it("bản trong ui khớp contract và không có cặp trùng", () => {
    expect(DEFAULT_SHORTCUTS).toEqual(contract.actions);
    expect(findConflicts(DEFAULT_SHORTCUTS)).toEqual([]);
    expect(setup().reg.conflicts()).toEqual([]);
  });

  it.each<[string, ShortcutSpec["scope"], string, string]>([
    ["cùng phạm vi", "library", "KeyP", "library.flag_pick"],
    ["global với module", "global", "KeyP", "library.flag_pick"],
    ["module với global", "edit", "Ctrl+KeyZ", "edit.undo"],
  ])("cặp trùng giả lập (%s) chỉ rõ actionId", (_, scope, combo, other) => {
    const fake: ShortcutSpec = { actionId: "fake.dup", keys: [combo], scope, toolKey: "x" };
    expect(findConflicts([...DEFAULT_SHORTCUTS, fake])).toEqual([{ combo, a: other, b: "fake.dup" }]);
    expect(() => setup().reg.register({ ...fake, run: () => {} })).toThrow(`${other} / fake.dup`);
  });

  it("hai module khác nhau được dùng chung phím; actionId trùng bị từ chối", () => {
    const { reg } = setup();
    reg.register({ actionId: "retouch.clone", keys: ["KeyC"], scope: "retouch", toolKey: "x", run: () => {} });
    const dup = { actionId: "edit.undo", keys: [], scope: "global" as const, toolKey: "x", run: () => {} };
    expect(() => reg.register(dup)).toThrow("edit.undo");
  });
});

describe("dispatch (REQ-U01-10)", () => {
  it("chuẩn hóa code + phím bổ trợ, lọc phạm vi, preventDefault", () => {
    const { reg, calls } = setup();
    const e = key("KeyZ", { ctrlKey: true, shiftKey: true, key: "Z" });
    expect(reg.dispatch(e, idle)).toBe(true);
    expect(e.defaultPrevented).toBe(true);
    expect(reg.dispatch(key("Slash", { shiftKey: true }), idle)).toBe(true);
    expect(reg.dispatch(key("KeyS", { ctrlKey: true, altKey: true, shiftKey: true }), idle)).toBe(true);
    expect(reg.dispatch(key("KeyP"), { ...idle, module: "edit" })).toBe(false);
    expect(reg.dispatch(key("KeyP", { metaKey: true }), idle)).toBe(false);
    expect(calls).toEqual(["edit.redo", "shell.shortcut_sheet", "batch.autosync.toggle"]);
  });

  it("enabledWhen false → không chạy, không chặn mặc định", () => {
    const reg = createShortcutRegistry(String);
    const run = vi.fn();
    reg.register({ actionId: "a", keys: ["KeyA"], scope: "global", toolKey: "x", run, enabledWhen: () => false });
    const e = key("KeyA");
    expect(reg.dispatch(e, idle)).toBe(false);
    expect(e.defaultPrevented).toBe(false);
    expect(run).not.toHaveBeenCalled();
  });

  it("list(locale) trả nhãn theo locale và bản sao của keys", () => {
    const { reg } = setup();
    const redo = () => reg.list("en").find((a) => a.actionId === "edit.redo");
    expect(redo()).toEqual({
      actionId: "edit.redo",
      scope: "global",
      label: "en:common.shell.menu",
      keys: ["Ctrl+KeyY", "Ctrl+Shift+KeyZ"],
    });
    redo()?.keys.push("KeyQ");
    expect(redo()?.keys).toHaveLength(2);
  });
});

// TC-UNIT-SHELL-007: IME (AC-U01-09, REQ-U01-11). Chuỗi sự kiện MÔ PHỎNG theo hành vi đã biết của
// từng bộ gõ, chưa ghi từ máy thật (kiểm trên Windows ở TC-E2E-013).
describe("TC-UNIT-SHELL-007 IME và ô nhập", () => {
  const fixtures: Record<string, [KeyboardEvent, DispatchContext][]> = {
    "Windows IME Telex (isComposing / 229)": [
      [key("KeyP", { key: "Process", keyCode: 229 }), idle],
      [key("Digit5", { isComposing: true }), idle],
      [key("Backslash", { key: "Process", isComposing: true, keyCode: 229 }), idle],
      [key("Tab", { isComposing: true }), idle],
      [key("KeyZ", { ctrlKey: true, isComposing: true }), idle],
      [key("KeyX"), { ...idle, composing: true }],
    ],
    "Unikey/EVKey (không phát composition, gửi Backspace + ký tự)": [
      [key("KeyP", { key: "p" }), typing],
      [key("Backspace", { key: "Backspace" }), typing],
      [key("", { key: "ô" }), typing],
      [key("Backslash", { key: "\\" }), typing],
      [key("Digit5", { key: "5" }), typing],
      [key("Tab", { key: "Tab" }), typing],
      [key("KeyZ", { ctrlKey: true }), typing],
      [key("Digit2", { ctrlKey: true, altKey: true, modifierAltGraph: true }), typing],
    ],
  };
  it.each(Object.entries(fixtures))("%s: không hành động nào được gọi", (_, events) => {
    const { reg, calls } = setup();
    for (const [e, ctx] of events) {
      expect(reg.dispatch(e, ctx)).toBe(false);
      expect(e.defaultPrevented).toBe(false);
    }
    expect(calls).toEqual([]);
  });

  it("trong ô nhập chỉ còn F1, F6 và tổ hợp Ctrl/Alt được phép", () => {
    const { reg, calls } = setup();
    for (const e of [key("F1"), key("F6"), key("Comma", { ctrlKey: true })]) reg.dispatch(e, typing);
    expect(calls).toEqual(["shell.guide", "shell.cycle_region", "settings.open"]);
  });

  it("allowInTextInput khai sai cho phím một-phím vẫn bị chặn", () => {
    const reg = createShortcutRegistry(String);
    const a = { actionId: "a", keys: ["KeyA"], scope: "global" as const, toolKey: "x", run: () => {} };
    reg.register({ ...a, allowInTextInput: true });
    expect(reg.dispatch(key("KeyA"), typing)).toBe(false);
  });

  it("isTextInput: ô nhập văn bản/số, textarea, contenteditable", () => {
    const el = (html: string) => {
      document.body.innerHTML = html;
      return document.body.firstElementChild;
    };
    const yes = ["<input>", '<input type="search">', '<input type="number">', "<textarea></textarea>"];
    for (const html of [...yes, '<div contenteditable=""></div>']) expect(isTextInput(el(html)), html).toBe(true);
    const no = ['<input type="checkbox">', '<input type="range">', "<button></button>"];
    for (const html of [...no, '<div contenteditable="false"></div>']) expect(isTextInput(el(html)), html).toBe(false);
    expect(isTextInput(null)).toBe(false);
  });
});
