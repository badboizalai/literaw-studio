// TC-UNIT-ONB-008
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import en from "../../../locales/en.json";
import viLocale from "../../../locales/vi.json";
import contract from "../../../specs/features/SPEC-U07-onboarding/contracts/tour.json";
import { t } from "../../src/lib/i18n";
import GuidedTour from "../../src/lib/onboarding/tour/GuidedTour.svelte";
import tour from "../../src/lib/onboarding/tour/tour.json";
import { createTourEngine } from "../../src/lib/onboarding/tour/tourEngine";

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it("matches the six-step contract and references tool leaves and messages in both locales", () => {
  expect(tour).toEqual(contract);
  for (const locale of [viLocale, en]) {
    const entries = (key: string) => key.split(".").reduce<unknown>(
      (entry, part) => (entry as Record<string, unknown> | undefined)?.[part], locale,
    );
    for (const step of tour.steps) {
      for (const key of [step.titleKey, step.bodyKey]) expect(entries(key)).toEqual(expect.any(String));
      for (const key of step.target.helpKeys ?? []) {
        for (const field of ["label", "tooltip_short", "tooltip_long", "guide_anchor"]) {
          expect(entries(`${key}.${field}`)).toEqual(expect.any(String));
        }
      }
    }
  }
});

it("matches each step in order, deferring completion until the pointer is released", () => {
  const engine = createTourEngine(true);
  const complete = (event: string, payload?: Record<string, unknown>) => engine.signal({ event, payload });
  for (const spec of tour.steps) {
    expect(engine.step?.id).toBe(spec.id);
    engine.targetFound(true);
    engine.setDragging(true);
    complete("unrelated");
    if (spec.completeOn.where) complete(spec.completeOn.event, { source: "ui" });
    engine.setDragging(false);
    expect(engine.step?.id).toBe(spec.id);
    engine.setDragging(true);
    for (let n = 0; n < (spec.completeOn.count ?? 1); n++) {
      complete(spec.completeOn.event, spec.completeOn.where);
      expect(engine.step?.id).toBe(spec.id);
    }
    engine.setDragging(false);
  }
  expect(engine.step).toBeUndefined();
  expect(engine.skipped).toEqual([]);
});

it("records manual skips and the face requirement", () => {
  const engine = createTourEngine(false);
  engine.skip();
  engine.skip();
  engine.skip();
  engine.skip();
  expect(engine.step?.id).toBe("export");
  expect(engine.skipped).toEqual(["open", "auto", "preset", "help", "retouch"]);
});

it("handles the alternate Help target, skips missing targets at 3 seconds and supports Escape", async () => {
  const canvas = document.createElement("main");
  canvas.dataset.region = "main";
  const target = document.createElement("button");
  target.dataset.helpKey = "edit.basic.auto";
  document.body.append(canvas, target);
  const visible = [new DOMRect(500, 200, 100, 40)] as unknown as DOMRectList;
  vi.spyOn(canvas, "getClientRects").mockReturnValue(visible);
  vi.spyOn(target, "getClientRects").mockReturnValue(visible);
  mockIPC((command) => {
    if (command === "samples_list") return [{ id: tour.sampleId, hasFace: true }];
    if (command === "samples_open") return { path: "/samples/test.raw" };
    if (command === "lib_open_path") return { imageId: "sample" };
  }, { shouldMockEvents: true });
  const onclose = vi.fn();
  const select = vi.fn();
  const view = render(GuidedTour, { select, onclose });
  try {
    await screen.findByText(t("common.tour.step_2.title"));
    const shellKeydown = vi.fn();
    window.addEventListener("keydown", shellKeydown, { once: true });
    try {
      await fireEvent.keyDown(screen.getByRole("dialog"), { key: "Tab" });
      expect(shellKeydown).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", shellKeydown);
    }
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const skip = () => fireEvent.click(screen.getByRole("button", {
      name: t("common.onboarding.tour_skip_step.label"),
    }));
    await skip();
    await vi.advanceTimersByTimeAsync(2999);
    expect(screen.getByText(t("common.tour.step_3.title"))).toBeTruthy();
    await vi.advanceTimersByTimeAsync(1);
    expect(screen.getByText(t("common.tour.step_4.title"))).toBeTruthy();
    await vi.advanceTimersByTimeAsync(3000);
    expect(screen.getByText(t("common.tour.step_4.title"))).toBeTruthy();
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { sourceKey: "edit.basic.auto" } }));
    await tick();
    expect(select).toHaveBeenLastCalledWith("retouch");
    await vi.advanceTimersByTimeAsync(3000);
    expect(select).toHaveBeenLastCalledWith("export");
    await vi.advanceTimersByTimeAsync(3000);
    expect(screen.getByText(t("common.tour.finished"))).toBeTruthy();
    expect(screen.getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      t("common.tour.step_2.title"),
      t("common.tour.step_3.title"),
      t("common.tour.step_5.title"),
      t("common.tour.step_6.title"),
    ]);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onclose).toHaveBeenCalledOnce();
  } finally {
    view.unmount();
    canvas.remove();
    target.remove();
  }
});

it("closes without opening a sample when the manifest is empty", async () => {
  const ipc = vi.fn(() => []);
  mockIPC(ipc, { shouldMockEvents: true });
  const onclose = vi.fn();
  render(GuidedTour, { select: vi.fn(), onclose });
  await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
  expect(ipc.mock.calls.map((args: unknown[]) => args[0])).toEqual(["samples_list"]);
});
