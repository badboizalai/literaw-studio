import type { ToolKey } from "../../i18n/keys.gen";
import { watchTourSignals, type TourSignal } from "../signals.svelte";
import { COACH_GAP_MS, createCoachScheduler, type CoachMark, type CoachPrefs } from "./scheduler";

const COACH_ACTIVE_MS = 300_000;
const MASK_SELECTOR = '[data-help-key^="edit.mask."]';

const marks: CoachMark[] = [
  { id: "cm01", textKey: "common.coach.cm01", trigger: { event: "module:shown", where: { module: "edit" } } },
  { id: "cm02", textKey: "common.coach.cm02", trigger: { event: "ui:adjusted", count: 1 } },
  { id: "cm03", textKey: "common.coach.cm03", trigger: { event: "ui:adjusted", count: 4 } },
  { id: "cm04", textKey: "common.coach.cm04", trigger: { event: "module:shown", where: { module: "retouch" } }, target: { helpKey: "retouch.skin.smooth_natural" } },
  { id: "cm05", textKey: "common.coach.cm05", trigger: { event: "mask:shown" }, target: { helpKey: "edit.mask.subject" } },
  { id: "cm06", textKey: "common.coach.cm06", trigger: { event: "module:shown", where: { module: "export" } }, target: { helpKey: "export.preset.web" as ToolKey } },
  { id: "cm07", textKey: "common.coach.cm07", trigger: { afterActiveMs: COACH_ACTIVE_MS } },
];

function findCoachElement(selector: string) {
  return [...document.querySelectorAll<HTMLElement>(selector)].find((node) =>
    !node.closest("[hidden], [inert]") &&
    getComputedStyle(node).visibility === "visible" &&
    node.checkVisibility?.() !== false);
}

function coachTarget(mark: CoachMark) {
  if (mark.id === "cm01") return findCoachElement('.mode-switch [role="radiogroup"]');
  return mark.target && findCoachElement(`[data-help-key="${CSS.escape(mark.target.helpKey)}"]`);
}

function hasTarget(mark: CoachMark) {
  return (!mark.target && mark.id !== "cm01") || Boolean(coachTarget(mark));
}

export function createCoachTriggers(offer: (mark: CoachMark) => void) {
  let adjustments = 0;
  return ({ event, payload }: TourSignal) => {
    if (event === "ui:adjusted") adjustments++;
    for (const mark of marks) {
      const { trigger } = mark;
      if ("event" in trigger) {
        if (event !== trigger.event || (trigger.count !== undefined && trigger.count !== adjustments)) continue;
        if (!Object.entries(trigger.where ?? {}).every(([key, value]) => payload?.[key] === value)) continue;
      } else if (event !== "active:five-minutes") continue;
      const helpKey = payload?.helpKey;
      if (mark.id === "cm02" && typeof helpKey !== "string") continue;
      const candidate = mark.id === "cm02"
        ? { ...mark, target: { helpKey: helpKey as ToolKey } }
        : mark;
      if (hasTarget(candidate)) offer(candidate);
    }
  };
}

export interface ActiveCoach {
  mark: CoachMark;
  target?: HTMLElement;
}

export function watchCoachMarks(
  read: () => CoachPrefs,
  write: (prefs: CoachPrefs) => void,
  tourActive: () => boolean,
  show: (coach: ActiveCoach | undefined) => void,
) {
  const scheduler = createCoachScheduler(read, write, hasTarget);
  let current: ActiveCoach | undefined;
  let visible: ActiveCoach | undefined;
  let dragging = false;
  let maskShown = false;
  let cooldown: ReturnType<typeof setTimeout> | undefined;
  const context = () => ({
    dragging,
    tourActive: tourActive(),
    dialogOpen: document.hidden || Boolean(document.querySelector('[aria-modal="true"]')),
  });

  function display(mark: CoachMark | null) {
    if (mark) {
      current = { mark, target: coachTarget(mark) };
      clearTimeout(cooldown);
      cooldown = setTimeout(update, COACH_GAP_MS);
    }
    const ctx = context();
    const next = ctx.dialogOpen || ctx.tourActive ? undefined : current;
    if (visible !== next) {
      visible = next;
      show(next);
    }
  }

  const trigger = createCoachTriggers((mark) => display(scheduler.offer(mark, performance.now(), context())));
  const signals = watchTourSignals(trigger, (value) => {
    dragging = value;
    update();
  });

  function update() {
    if (current && (!read().coachMarksEnabled || (current.target && coachTarget(current.mark) !== current.target))) {
      current = undefined;
      scheduler.release();
    }
    const mask = Boolean(findCoachElement(MASK_SELECTOR));
    const appeared = mask && !maskShown;
    maskShown = mask;
    if (appeared) trigger({ event: "mask:shown" });
    display(scheduler.flush(performance.now(), context()));
  }

  const observer = new MutationObserver(update);
  observer.observe(document.body, {
    subtree: true,
    childList: true,
    attributeFilter: ["aria-modal", "class", "data-help-key", "hidden", "inert", "style"],
  });
  let remaining = COACH_ACTIVE_MS;
  let startedAt = 0;
  let activeTimer: ReturnType<typeof setTimeout> | undefined;
  function visibility() {
    if (activeTimer !== undefined) {
      clearTimeout(activeTimer);
      activeTimer = undefined;
      remaining -= performance.now() - startedAt;
    }
    if (!document.hidden && remaining > 0) {
      startedAt = performance.now();
      activeTimer = setTimeout(() => {
        activeTimer = undefined;
        remaining = 0;
        trigger({ event: "active:five-minutes" });
      }, remaining);
    }
    update();
  }
  document.addEventListener("visibilitychange", visibility);
  visibility();

  return {
    showModule: signals.showModule,
    update,
    dismiss(disableAll: boolean) {
      if (!visible) return;
      scheduler.dismiss(visible.mark.id, disableAll);
      current = undefined;
      update();
    },
    stop() {
      observer.disconnect();
      signals.stop();
      clearTimeout(cooldown);
      clearTimeout(activeTimer);
      document.removeEventListener("visibilitychange", visibility);
    },
  };
}
