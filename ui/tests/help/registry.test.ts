import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setLocale } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import DevHelpOverlay from "../../src/lib/help/DevHelpOverlay.svelte";
import { help } from "../../src/lib/help/help.action";
import { createHelpRegistry, helpRegistry } from "../../src/lib/help/registry.svelte";

const KEY: ToolKey = "common.settings.tooltip_delay";
const BAD = "common.nope.nothing" as ToolKey;
const el = (tag = "button") => document.body.appendChild(document.createElement(tag));
const chord = () => {
  window.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyH", ctrlKey: true, altKey: true }));
  flushSync();
};

afterEach(async () => {
  document.body.innerHTML = "";
  await setLocale("vi");
});

// TC-UNIT-HELP-001
describe("HelpRegistry", () => {
  it("counts mounted elements per key and forgets them on unregister", () => {
    const registry = createHelpRegistry();
    const offs = Array.from({ length: 400 }, () => registry.register(el(), KEY));
    expect(registry.mounted().get(KEY)).toBe(400);
    offs.forEach((off) => off());
    offs[0]!(); // twice is harmless
    expect(registry.mounted().size).toBe(0);
  });

  it("reports mounted keys that lack a tooltip field in the locale", () => {
    const registry = createHelpRegistry();
    registry.register(el(), KEY);
    registry.register(el(), BAD);
    expect(registry.missing("vi")).toEqual([BAD]);
    expect(registry.missing("en")).toEqual([BAD]);
  });

  it("snapshot lists interactive elements without a help key", () => {
    const registry = createHelpRegistry();
    const main = el("main");
    main.dataset.module = "edit";
    el().dataset.helpKey = KEY;
    const wrapper = el("span"); // HelpTip registers the wrapper, not the control
    registry.register(wrapper, KEY);
    wrapper.appendChild(el());
    el().id = "naked";
    el().setAttribute("aria-hidden", "true");
    el("div").setAttribute("role", "slider");
    expect(registry.snapshot()).toEqual({
      route: "edit",
      uiLevel: "basic",
      interactiveWithoutKey: ["button#naked", "div[role=slider]"],
      keys: [KEY],
    });
  });

  it("is fed by use:help, including key changes and destroy", () => {
    const action = help(el(), KEY);
    expect(helpRegistry.mounted().get(KEY)).toBe(1);
    action.update(BAD);
    expect([...helpRegistry.mounted().keys()]).toEqual([BAD]);
    action.destroy();
    expect(helpRegistry.mounted().size).toBe(0);
    expect(window.__literawHelp).toBe(helpRegistry);
  });
});

describe("DevHelpOverlay", () => {
  it("warns once per missing key and outlines it only after Ctrl+Alt+H", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const overlay = mount(DevHelpOverlay, { target: document.body });
    flushSync();
    const node = el();
    const action = help(node, BAD);
    flushSync();
    const warnings = () => warn.mock.calls.filter(([m]) => String(m).startsWith("help:"));
    expect(warnings()).toHaveLength(1);
    expect(node.style.outline).toBe("");
    chord();
    expect(node.style.outline).toContain("red");
    expect(document.body.textContent).toContain(BAD);
    expect(warnings()).toHaveLength(1);
    chord();
    expect(node.style.outline).toBe("");
    action.destroy();
    void unmount(overlay);
    warn.mockRestore();
  });
});
