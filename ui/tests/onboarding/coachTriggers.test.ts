// TC-UNIT-ONB-009
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, it, vi } from "vitest";
import { createCoachTriggers, watchCoachMarks } from "../../src/lib/onboarding/coach/coachmarks";
import { watchTourSignals } from "../../src/lib/onboarding/signals.svelte";

afterEach(() => {
  document.body.replaceChildren();
  clearMocks();
});

function control(key: string) {
  const button = document.createElement("button");
  button.dataset.helpKey = key;
  document.body.append(button);
  return button;
}

it("counts only UI changes attributed to input, once per help key", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  const signal = vi.fn();
  const { stop } = watchTourSignals(signal, vi.fn());
  const first = control("edit.basic.exposure");
  const second = control("edit.basic.contrast");
  try {
    await emit("dev://params-changed", { source: "ui" });
    first.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "ArrowUp" }));
    await emit("dev://params-changed", { source: "undo" });
    await emit("dev://params-changed", { source: "ui" });
    await emit("dev://params-changed", { source: "ui" });
    second.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    await emit("dev://params-changed", { source: "ui" });
    expect(signal.mock.calls.map(([event]) => event).filter(({ event }) => event === "ui:adjusted"))
      .toEqual([
        { event: "ui:adjusted", payload: { helpKey: first.dataset.helpKey } },
        { event: "ui:adjusted", payload: { helpKey: second.dataset.helpKey } },
      ]);
  } finally {
    stop();
  }
});

it("resolves all contract triggers and skips missing or hidden targets", () => {
  const offer = vi.fn();
  const trigger = createCoachTriggers(offer);
  const moduleShown = (module: string) => trigger({ event: "module:shown", payload: { module } });
  moduleShown("edit");
  expect(offer).not.toHaveBeenCalled();
  const mode = document.createElement("div");
  mode.className = "mode-switch";
  const group = document.createElement("div");
  group.setAttribute("role", "radiogroup");
  mode.append(group);
  document.body.append(mode);
  moduleShown("edit");
  for (const helpKey of ["edit.basic.exposure", "edit.basic.contrast", "edit.basic.highlights", "edit.basic.shadows"]) {
    control(helpKey);
    trigger({ event: "ui:adjusted", payload: { helpKey } });
  }
  const skin = control("retouch.skin.smooth_natural");
  skin.hidden = true;
  moduleShown("retouch");
  skin.hidden = false;
  moduleShown("retouch");
  control("edit.mask.subject");
  trigger({ event: "mask:shown" });
  control("export.preset.web");
  moduleShown("export");
  trigger({ event: "active:five-minutes" });
  expect(offer.mock.calls.map(([mark]) => mark.id)).toEqual([
    "cm01", "cm02", "cm03", "cm04", "cm05", "cm06", "cm07",
  ]);
  expect(offer.mock.calls[1]?.[0].target).toEqual({ helpKey: "edit.basic.exposure" });
});

it("drops a queued mark when its target disappears and only saves a visible dismissal", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  let prefs = { coachMarksEnabled: true, coachMarksSeen: [] as string[] };
  const show = vi.fn();
  let tour = true;
  const runtime = watchCoachMarks(() => prefs, (next) => { prefs = next; }, () => tour, show);
  try {
    const skin = control("retouch.skin.smooth_natural");
    runtime.showModule("retouch");
    expect(show).not.toHaveBeenCalled();
    skin.remove();
    tour = false;
    runtime.update();
    expect(show).not.toHaveBeenCalled();
    expect(prefs.coachMarksSeen).toEqual([]);
    const target = control("edit.mask.subject");
    await Promise.resolve();
    expect(show).toHaveBeenLastCalledWith({ mark: expect.objectContaining({ id: "cm05" }), target });
    runtime.dismiss(true);
    expect(prefs).toEqual({ coachMarksEnabled: false, coachMarksSeen: ["cm05"] });
    expect(show).toHaveBeenLastCalledWith(undefined);
  } finally {
    runtime.stop();
    await Promise.resolve();
  }
});

it("counts five minutes in the visible document and stops the timer on teardown", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(false);
  vi.useFakeTimers();
  const show = vi.fn();
  const runtime = watchCoachMarks(() => ({ coachMarksEnabled: true, coachMarksSeen: [] }),
    vi.fn(), () => false, show);
  try {
    await vi.advanceTimersByTimeAsync(180_000);
    hidden.mockReturnValue(true);
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(180_000);
    expect(show).not.toHaveBeenCalled();
    hidden.mockReturnValue(false);
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(119_999);
    expect(show).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(show).toHaveBeenCalledExactlyOnceWith({
      mark: expect.objectContaining({ id: "cm07" }),
      target: undefined,
    });
  } finally {
    runtime.stop();
    expect(vi.getTimerCount()).toBe(0);
    vi.useRealTimers();
    hidden.mockRestore();
  }
});
