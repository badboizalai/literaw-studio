import type { Locale, OnboardingState_Serialize } from "../ipc/bindings";
import type { UiLevel } from "../shell/registry/panels";
import { mapGenres } from "./genre/mapping";
import { SKILL_TO_LEVEL, type Genre, type OnboardingDraft, type SkillLevel } from "./types";

const LEVEL_TO_SKILL: Record<UiLevel, SkillLevel> = {
  oneclick: "beginner",
  basic: "hobbyist",
  advanced: "pro",
};

export function createOnboardingStore(
  initial: OnboardingState_Serialize,
  locale: Locale,
  write: (state: OnboardingState_Serialize) => Promise<void>,
) {
  let state = $state.raw(initial);
  let selectedSkill = $state(initial.skill);
  const draft: OnboardingDraft = $state({
    locale,
    genres: [...initial.genres],
    gpu: initial.gpu && { ...initial.gpu },
    get skill() {
      return selectedSkill ?? LEVEL_TO_SKILL[suggestions.suggestedLevel];
    },
    set skill(value: SkillLevel) {
      selectedSkill = value;
    },
  });
  const suggestions = $derived(mapGenres(draft.genres));
  let completion: Promise<void> | undefined;

  return {
    get state() { return state; },
    draft,
    get level() { return SKILL_TO_LEVEL[draft.skill]; },
    toggleGenre(genre: Genre): boolean {
      if (draft.genres.includes(genre)) {
        draft.genres = draft.genres.filter((selected) => selected !== genre);
      } else if (draft.genres.length < 3) {
        draft.genres.push(genre);
      } else {
        return false;
      }
      return true;
    },
    finish(skipped: boolean): Promise<void> {
      if (!completion) {
        const next: OnboardingState_Serialize = {
          ...state,
          setupVersion: 1,
          skipped,
          genres: [...draft.genres],
          skill: draft.skill,
          ...(draft.gpu && { gpu: { ...draft.gpu } }),
        };
        completion = Promise.resolve().then(async () => {
          await write(next);
          state = next;
        }).catch((error: unknown) => {
          completion = undefined;
          throw error;
        });
      }
      return completion;
    },
  };
}
