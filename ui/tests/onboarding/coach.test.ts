// TC-UNIT-ONB-009
import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../locales/en.json";
import viLocale from "../../../locales/vi.json";
import { setLocale } from "../../src/lib/i18n";
import CoachMark from "../../src/lib/onboarding/coach/CoachMark.svelte";
import {
  COACH_GAP_MS,
  createCoachScheduler,
  type CoachMark as Mark,
  type CoachPrefs,
} from "../../src/lib/onboarding/coach/scheduler";

const mark = (id: Mark["id"]): Mark => ({
  id,
  textKey: `common.coach.${id}`,
  trigger: { event: "module:shown" },
});
const idle = { dragging: false, tourActive: false, dialogOpen: false };

function setup(prefs: CoachPrefs = { coachMarksEnabled: true, coachMarksSeen: [] }) {
  let saved = prefs;
  const scheduler = createCoachScheduler(
    () => saved,
    (next) => {
      saved = next;
    },
  );
  return { scheduler, saved: () => saved, reset: (next: CoachPrefs) => (saved = next) };
}

describe("TC-UNIT-ONB-009 coach scheduler", () => {
  it("holds CM-03, offered 30 s after CM-02, until the 2 minute mark", () => {
    const { scheduler } = setup();
    expect(scheduler.offer(mark("cm02"), 0, idle)?.id).toBe("cm02");
    scheduler.dismiss("cm02", false);
    expect(scheduler.offer(mark("cm03"), 30_000, idle)).toBeNull();
    expect(scheduler.flush(COACH_GAP_MS - 1, idle)).toBeNull();
    expect(scheduler.flush(COACH_GAP_MS, idle)?.id).toBe("cm03");
  });

  it("keeps one waiting mark, the first", () => {
    const { scheduler } = setup();
    scheduler.offer(mark("cm01"), 0, idle);
    scheduler.dismiss("cm01", false);
    scheduler.offer(mark("cm02"), 1, idle);
    scheduler.offer(mark("cm03"), 2, idle);
    expect(scheduler.flush(COACH_GAP_MS, idle)?.id).toBe("cm02");
    scheduler.dismiss("cm02", false);
    expect(scheduler.flush(COACH_GAP_MS * 3, idle)).toBeNull();
  });

  it.each(["dragging", "tourActive", "dialogOpen"] as const)("waits while %s", (flag) => {
    const { scheduler } = setup();
    expect(scheduler.offer(mark("cm02"), 0, { ...idle, [flag]: true })).toBeNull();
    expect(scheduler.flush(1, { ...idle, [flag]: true })).toBeNull();
    expect(scheduler.flush(2, idle)?.id).toBe("cm02");
  });

  it("does not replace a mark that is still on screen", () => {
    const { scheduler } = setup();
    scheduler.offer(mark("cm01"), 0, idle);
    expect(scheduler.offer(mark("cm02"), COACH_GAP_MS, idle)).toBeNull();
    scheduler.dismiss("cm01", false);
    expect(scheduler.flush(COACH_GAP_MS, idle)?.id).toBe("cm02");
  });

  it("saves 'got it' and never offers that mark again", () => {
    const { scheduler, saved } = setup();
    scheduler.offer(mark("cm01"), 0, idle);
    scheduler.dismiss("cm01", false);
    expect(saved().coachMarksSeen).toEqual(["cm01"]);
    expect(scheduler.offer(mark("cm01"), COACH_GAP_MS, idle)).toBeNull();
  });

  it("stays silent after 'disable' until hints are turned back on", () => {
    const { scheduler, saved, reset } = setup();
    scheduler.offer(mark("cm01"), 0, idle);
    scheduler.offer(mark("cm02"), 1, idle);
    scheduler.dismiss("cm01", true);
    expect(saved().coachMarksEnabled).toBe(false);
    expect(scheduler.flush(COACH_GAP_MS, idle)).toBeNull();
    expect(scheduler.offer(mark("cm03"), COACH_GAP_MS, idle)).toBeNull();
    reset({ coachMarksEnabled: true, coachMarksSeen: [] });
    expect(scheduler.flush(COACH_GAP_MS, idle)).toBeNull();
    expect(scheduler.offer(mark("cm01"), COACH_GAP_MS, idle)?.id).toBe("cm01");
  });
});

describe("TC-UNIT-ONB-009 CoachMark component", () => {
  beforeEach(() => setLocale("vi"));
  afterEach(() => {
    cleanup();
    document.body.innerHTML = "";
  });

  function show() {
    const target = document.body.appendChild(document.createElement("button"));
    const ondismiss = vi.fn<(disableAll: boolean) => void>();
    const view = render(CoachMark, { props: { mark: mark("cm02"), target, ondismiss } });
    return { target, ondismiss, view };
  }

  it("is a non-modal dialog with the translated text and no axe violations", async () => {
    const { view } = show();
    const dialog = screen.getByRole("dialog");
    expect(dialog.hasAttribute("aria-modal")).toBe(false);
    expect(dialog.textContent).toContain(viLocale.common.coach.cm02);
    expect((await axe.run(view.container)).violations).toEqual([]);
    setLocale("en");
    await vi.waitFor(() => expect(dialog.textContent).toContain(en.common.coach.cm02));
  });

  it.each([
    ["coach_got_it", false],
    ["coach_disable", true],
  ] as const)("%s reports disableAll=%s and returns focus to the target", async (key, all) => {
    const { target, ondismiss } = show();
    const button = screen.getByRole("button", { name: viLocale.common.onboarding[key].label });
    button.focus();
    await fireEvent.click(button);
    expect(ondismiss).toHaveBeenCalledExactlyOnceWith(all);
    expect(document.activeElement).toBe(target);
  });

  it("closes on Esc", async () => {
    const { ondismiss } = show();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(ondismiss).toHaveBeenCalledExactlyOnceWith(false);
  });

  it("leaves Esc to a modal dialog opened on top", async () => {
    const { ondismiss } = show();
    document.body.appendChild(document.createElement("div")).setAttribute("aria-modal", "true");
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(ondismiss).not.toHaveBeenCalled();
  });
});
