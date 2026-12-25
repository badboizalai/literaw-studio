import type { OnboardingAiRuntime } from "../../ipc/bindings";
import type { ClassifyGpu } from "../types";

export const classifyGpu: ClassifyGpu = (selftest, runtime, checkedAt) => {
  let ai: OnboardingAiRuntime = "unknown";
  if (runtime?.initialized && runtime.provider) {
    ai = runtime.provider === "cpu" ? "cpu" : "directml";
  }

  if (selftest === "unavailable") {
    return { verdict: "cpu", backend: "cpu", warp: false, ai, checkedAt };
  }
  if (selftest === "unknown") {
    return { verdict: "unknown", warp: false, ai, checkedAt };
  }

  const { tier, warp, backend, adapterName, ms } = selftest;
  return {
    verdict: tier === "C" || warp || ms > 2000 ? "slow" : "ready",
    tier,
    warp,
    backend,
    adapterName,
    selftestMs: ms,
    ai,
    checkedAt,
  };
};
