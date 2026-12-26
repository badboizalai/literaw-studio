// Coach mark scheduler (REQ-U07-19, -20): pure, the caller supplies the clock and the context.
import type { ToolKey } from "../../i18n/keys.gen";

export const COACH_GAP_MS = 120_000;

export interface CoachMark {
  id: "cm01" | "cm02" | "cm03" | "cm04" | "cm05" | "cm06" | "cm07";
  textKey: `common.coach.${CoachMark["id"]}`;
  trigger: { event: string; where?: Record<string, unknown>; count?: number } | { afterActiveMs: number };
  target?: { helpKey: ToolKey };
}

export interface CoachContext {
  dragging: boolean;
  tourActive: boolean;
  dialogOpen: boolean;
}

export interface CoachPrefs {
  coachMarksEnabled: boolean;
  coachMarksSeen: string[];
}

export function createCoachScheduler(
  read: () => CoachPrefs,
  write: (next: CoachPrefs) => void,
  hasTarget: (mark: CoachMark) => boolean = () => true,
) {
  let shown: CoachMark["id"] | null = null;
  let waiting: CoachMark | null = null;
  let lastShownAt = -Infinity;

  const wanted = (cm: CoachMark) => {
    const prefs = read();
    return prefs.coachMarksEnabled && !prefs.coachMarksSeen.includes(cm.id);
  };

  /** Returns the waiting mark if it may be shown now; call again once the blocker may be gone. */
  function flush(now: number, ctx: CoachContext): CoachMark | null {
    if (waiting && (!wanted(waiting) || !hasTarget(waiting))) waiting = null;
    const busy = shown !== null || ctx.dragging || ctx.tourActive || ctx.dialogOpen;
    if (!waiting || busy || now - lastShownAt < COACH_GAP_MS) return null;
    const cm = waiting;
    waiting = null;
    shown = cm.id;
    lastShownAt = now;
    return cm;
  }

  return {
    offer(cm: CoachMark, now: number, ctx: CoachContext): CoachMark | null {
      if (cm.id !== shown && wanted(cm)) waiting ??= cm;
      return flush(now, ctx);
    },
    flush,
    release(): void { shown = null; },
    dismiss(id: CoachMark["id"], disableAll: boolean): void {
      const prefs = read();
      if (shown === id) shown = null;
      if (disableAll) waiting = null;
      write({
        coachMarksEnabled: prefs.coachMarksEnabled && !disableAll,
        coachMarksSeen: [...new Set([...prefs.coachMarksSeen, id])],
      });
    },
  };
}
