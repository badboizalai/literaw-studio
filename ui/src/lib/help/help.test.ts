import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../../locales/en.json";
import vi_ from "../../../../locales/vi.json";
import { setLocale } from "../i18n";
import HelpTip from "./HelpTip.svelte";
import { help, helpController, type HelpParams } from "./help.action";
import { parseLong } from "./parseLong";
import { preferredPlacement } from "./position";

const viTool = vi_.common.settings.tooltip_delay;
// HelpTipBody renders tooltip_long as titled blocks, so compare section by section.
const viSections = Object.values(parseLong(viTool.tooltip_long, vi_.common.tooltip)).filter((v) => typeof v === "string" && v !== viTool.tooltip_long);
const enTool = en.common.settings.tooltip_delay;
const KEY = "common.settings.tooltip_delay";
const ms = (n: number) => {
  vi.advanceTimersByTime(n);
  flushSync();
};
const tip = () => document.querySelector('[role="tooltip"]');
const pointer = (el: Element, type: string, pointerType = "mouse") =>
  el.dispatchEvent(new PointerEvent(type, { pointerType, bubbles: !/enter|leave/.test(type) }));
const press = (key: string) => {
  window.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  flushSync();
};

let actions: { destroy(): void }[] = [];
function control(params: HelpParams, tag = "button") {
  const el = document.body.appendChild(document.createElement(tag));
  actions.push(help(el, params));
  return el;
}

beforeEach(async () => {
  vi.useFakeTimers();
  await setLocale("vi");
});
afterEach(() => {
  actions.forEach((a) => a.destroy());
  actions = [];
  helpController.close();
  helpController.setDragging(false);
  document.body.innerHTML = "";
  ms(10_000); // leave the warm-up window
  vi.useRealTimers();
});

describe("HelpTip rendering", () => {
  // TC-UNIT-TIP-004
  it("re-renders an open tooltip when the locale changes", async () => {
    const el = control(KEY);
    pointer(el, "pointerenter");
    ms(400);
    expect(tip()?.textContent).toContain(viTool.tooltip_short);
    await setLocale("en");
    flushSync();
    expect(tip()?.textContent).toContain(enTool.tooltip_short);
  });

  // TC-UNIT-TIP-005
  it("links the control with role=tooltip and aria-describedby, and restores it", () => {
    const el = control(KEY);
    el.setAttribute("aria-describedby", "own");
    el.focus();
    ms(400);
    expect(el.getAttribute("aria-describedby")).toBe(`own ${tip()?.id}`);
    press("Escape");
    expect(tip()).toBeNull();
    expect(el.getAttribute("aria-describedby")).toBe("own");
  });

  // TC-UNIT-TIP-005
  it("shows why a disabled control is locked, and default + reset hint for sliders", () => {
    const el = control({
      key: KEY,
      disabledReasonKey: "common.error.no_face",
      slider: { defaultValue: 400, format: (v) => `${v} ms` },
    });
    el.setAttribute("disabled", "");
    pointer(el, "pointerenter");
    ms(400);
    expect(tip()?.textContent).toContain(vi_.common.error.no_face);
    expect(tip()?.textContent).toContain(vi_.common.tooltip.default_value.replace("{value}", "400 ms"));
    expect(tip()?.textContent).toContain(vi_.common.tooltip.double_click_reset);
  });

  // TC-UNIT-TIP-005
  it("prefers the side facing the centre of the window", () => {
    expect(preferredPlacement({ left: 1200, width: 100 }, 1366)).toBe("left");
    expect(preferredPlacement({ left: 10, width: 100 }, 1366)).toBe("right");
  });

  // TC-UNIT-TIP-006
  it("shows the shortcut and renders tooltip_long as text with bold and line breaks", () => {
    const el = control({ key: KEY, shortcut: ["Ctrl", "Z"] });
    el.focus();
    press("F1");
    expect(tip()?.querySelector("kbd")?.textContent).toBe("Ctrl+Z");
    for (const section of viSections) expect(tip()?.textContent).toContain(section);
    expect(tip()?.querySelector("button")?.textContent).toContain(vi_.common.tooltip.guide_link);
  });

  // TC-UNIT-TIP-007
  it("opens L2 at once and emits help:open-guide with the anchor", () => {
    const open = vi.fn();
    window.addEventListener("help:open-guide", open);
    const el = control(KEY);
    pointer(el, "pointerenter");
    ms(400);
    press("Shift"); // no timer advance: L2 is synchronous
    tip()?.querySelector("button")?.click();
    expect((open.mock.calls[0][0] as CustomEvent).detail).toEqual({ anchor: viTool.guide_anchor, sourceKey: KEY });
    expect(tip()).toBeNull();
    window.removeEventListener("help:open-guide", open);
  });

  // TC-UNIT-TIP-007
  it("keeps L2 while focus moves into it; Esc returns focus to the control without reopening", () => {
    const el = control(KEY);
    el.focus();
    press("F1");
    tip()?.querySelector("button")?.focus();
    ms(1000);
    expect(tip()).not.toBeNull();
    press("Escape");
    ms(2000);
    expect(tip()).toBeNull();
    expect(document.activeElement).toBe(el);
  });

  // TC-UNIT-TIP-008
  it("hides while a slider is dragged, and long-press opens it on touch", () => {
    const slider = control(KEY, "input");
    slider.setAttribute("type", "range");
    pointer(slider, "pointerenter");
    ms(400);
    pointer(slider, "pointerdown");
    flushSync();
    expect(tip()).toBeNull();
    pointer(slider, "pointerup");

    const button = control(KEY);
    pointer(button, "pointerenter", "touch");
    pointer(button, "pointerdown", "touch");
    ms(500);
    pointer(button, "pointerup", "touch");
    pointer(button, "pointerleave", "touch");
    expect(tip()).not.toBeNull();
    pointer(document.body, "pointerdown", "touch");
    flushSync();
    expect(tip()).toBeNull();
  });

  // TC-UNIT-TIP-005
  it("<HelpTip> wraps a control, describes it and offers a ? button", () => {
    const children = createRawSnippet(() => ({ render: () => "<button>x</button>" }));
    const app = mount(HelpTip, { target: document.body, props: { key: KEY, icon: true, children } });
    flushSync();
    const [inner, icon] = document.querySelectorAll("button");
    expect(icon.getAttribute("aria-label")).toBe(vi_.common.tooltip.explain);
    icon.click();
    flushSync();
    for (const section of viSections) expect(tip()?.textContent).toContain(section);
    expect(inner.getAttribute("aria-describedby")).toBe(tip()?.id);
    unmount(app);
    flushSync();
    expect(tip()).toBeNull();
  });
});
