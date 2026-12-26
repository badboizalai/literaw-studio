import type { MessageKey, ToolKey } from "../../i18n/keys.gen";
import type { ModuleId } from "../../shell/registry/panels";
import type { TourSignal } from "../signals.svelte";
import definition from "./tour.json";

interface TourStep {
  id: string;
  titleKey: MessageKey;
  bodyKey: MessageKey;
  module: ModuleId;
  target: { helpKeys: ToolKey[] } | { region: "canvas" };
  completeOn: { event: string; where?: Record<string, unknown>; count?: number };
  requires?: { face?: boolean };
}

export const tour = definition as { version: 1; sampleId: string; steps: TourStep[] };

/** Advance only once the current step has a target, enough matches and no held pointer. */
export function createTourEngine(hasFace: boolean) {
  let index = 0;
  let matches = 0;
  let target = false;
  let dragging = false;
  const skipped: string[] = [];

  function advance() {
    index++;
    matches = 0;
    target = false;
    for (const step of tour.steps.slice(index)) {
      if (!step.requires?.face || hasFace) break;
      skipped.push(step.id);
      index++;
    }
  }

  function maybeAdvance() {
    if (target && !dragging && matches >= (tour.steps[index]?.completeOn.count ?? 1)) advance();
  }

  return {
    get step() { return tour.steps[index]; },
    get skipped(): readonly string[] { return skipped; },
    skip() {
      const step = tour.steps[index];
      if (!step) return;
      skipped.push(step.id);
      advance();
    },
    targetFound(found: boolean) {
      target = found;
      maybeAdvance();
    },
    setDragging(held: boolean) {
      dragging = held;
      maybeAdvance();
    },
    signal({ event, payload }: TourSignal) {
      const rule = tour.steps[index]?.completeOn;
      if (rule?.event !== event) return;
      if (!Object.entries(rule.where ?? {}).every(([key, value]) => payload?.[key] === value)) return;
      matches++;
      maybeAdvance();
    },
  };
}
