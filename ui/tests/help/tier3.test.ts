import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { help, helpController } from "../../src/lib/help/help.action";
import { setLocale, tTool } from "../../src/lib/i18n";
import viJson from "../../../locales/vi.json";

const KEY = "common.settings.tooltip_delay";
const ms = (n: number) => {
  vi.advanceTimersByTime(n);
  flushSync();
};
const press = (key: string) => {
  window.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  flushSync();
};
const tip = () => document.querySelector('[role="tooltip"]');

let destroy: (() => void) | undefined;
let el: HTMLElement;

beforeEach(async () => {
  vi.useFakeTimers();
  await setLocale("vi");
  el = document.body.appendChild(document.createElement("button"));
  destroy = help(el, KEY).destroy;
});
afterEach(() => {
  destroy?.();
  helpController.close();
  document.body.innerHTML = "";
  ms(10_000);
  vi.useRealTimers();
});

// TC-UNIT-HELP-008
describe("TC-UNIT-HELP-008 tier 3 via F1 twice and the guide button", () => {
  it("F1 on L2 emits help:open-guide once, closes, and returns focus to the control", () => {
    const open = vi.fn();
    window.addEventListener("help:open-guide", open);
    el.focus();
    press("F1");
    expect(tip()).not.toBeNull();
    press("F1");
    expect(open).toHaveBeenCalledTimes(1);
    expect((open.mock.calls[0][0] as CustomEvent).detail).toEqual({
      anchor: viJson.common.settings.tooltip_delay.guide_anchor,
      sourceKey: KEY,
    });
    expect(tip()).toBeNull();
    expect(document.activeElement).toBe(el);
    window.removeEventListener("help:open-guide", open);
  });

  it("the guide button emits once and returns focus to the control", () => {
    const open = vi.fn();
    window.addEventListener("help:open-guide", open);
    el.focus();
    press("F1");
    const btn = tip()!.querySelector("button")!;
    btn.focus();
    btn.click();
    expect(open).toHaveBeenCalledTimes(1);
    expect(tip()).toBeNull();
    expect(document.activeElement).toBe(el);
    window.removeEventListener("help:open-guide", open);
  });
});

// TC-UNIT-HELP-011
describe("TC-UNIT-HELP-011 guide anchor fallback", () => {
  it("in en, still emits the anchor from the locale fallback without an error", async () => {
    await setLocale("en");
    const open = vi.fn();
    window.addEventListener("help:open-guide", open);
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    el.focus();
    press("F1");
    press("F1");
    expect((open.mock.calls[0][0] as CustomEvent).detail.anchor).toBe(tTool(KEY, "guide_anchor"));
    expect(error).not.toHaveBeenCalled();
    error.mockRestore();
    window.removeEventListener("help:open-guide", open);
  });
});
