import { describe, expect, it } from "vitest";
import { classifyGpu } from "../../src/lib/onboarding/gpu/classify";
import type { GpuSelftest } from "../../src/lib/onboarding/types";

const checkedAt = "2026-12-25T00:00:00Z";
const tierB = { tier: "B", warp: false, backend: "dx12", adapterName: "GPU", ms: 2000 } satisfies GpuSelftest;

// TC-UNIT-ONB-005
describe("classifyGpu", () => {
  it.each([
    [tierB, "ready"],
    [{ ...tierB, tier: "A", backend: "vulkan" }, "ready"],
    [{ ...tierB, tier: "C", ms: 1000 }, "slow"],
    [{ ...tierB, warp: true, backend: "warp", ms: 1000 }, "slow"],
    [{ ...tierB, ms: 2001 }, "slow"],
  ] satisfies [GpuSelftest, string][])("classifies %j as %s and keeps the measurement", (test, verdict) => {
    expect(classifyGpu(test, { initialized: true, provider: "directml" }, checkedAt)).toEqual({
      verdict, tier: test.tier, warp: test.warp, backend: test.backend, adapterName: test.adapterName,
      selftestMs: test.ms, ai: "directml", checkedAt,
    });
  });

  it("distinguishes unavailable GPU from an unknown result", () => {
    expect(classifyGpu("unavailable", { initialized: true, provider: "cpu" }, checkedAt))
      .toEqual({ verdict: "cpu", backend: "cpu", warp: false, ai: "cpu", checkedAt });
    expect(classifyGpu("unknown", null, checkedAt))
      .toEqual({ verdict: "unknown", warp: false, ai: "unknown", checkedAt });
  });

  it("treats missing or uninitialized AI providers as unknown", () => {
    expect(classifyGpu(tierB, { initialized: true, provider: null }, checkedAt).ai).toBe("unknown");
    expect(classifyGpu(tierB, { initialized: false, provider: "cpu" }, checkedAt).ai).toBe("unknown");
  });
});
