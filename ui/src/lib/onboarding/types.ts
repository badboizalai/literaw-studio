import type {
  AiRuntimeDto_Serialize,
  GpuBackend,
  GpuTier,
  Locale,
  OnboardingGenre,
  OnboardingGpu_Serialize,
  OnboardingSkill,
} from "../ipc/bindings";
import type { UiLevel } from "../shell/registry/panels";

export type Genre = OnboardingGenre;
export type SkillLevel = OnboardingSkill;
export type GpuCheckResult = OnboardingGpu_Serialize;
export type { GpuVerdict } from "../ipc/bindings";

export const SKILL_TO_LEVEL: Record<SkillLevel, UiLevel> = {
  beginner: "oneclick",
  hobbyist: "basic",
  pro: "advanced",
};

export interface OnboardingDraft {
  locale: Locale;
  genres: Genre[];
  gpu?: GpuCheckResult;
  skill: SkillLevel;
}

export interface GpuSelftest {
  tier: GpuTier;
  warp: boolean;
  backend: GpuBackend;
  adapterName: string;
  ms: number;
}

export type ClassifyGpu = (
  selftest: GpuSelftest | "unavailable" | "unknown",
  ai: Pick<AiRuntimeDto_Serialize, "initialized" | "provider"> | null,
  checkedAt: string,
) => GpuCheckResult;
