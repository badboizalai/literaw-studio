import { describe, expect, it, vi } from "vitest";
import { createOnboardingStore } from "../../src/lib/onboarding/state.svelte";
import type { OnboardingState_Serialize } from "../../src/lib/ipc/bindings";

const initial: OnboardingState_Serialize = {
  schema: 1, setupVersion: null, skipped: false, genres: [],
  coachMarksEnabled: true, coachMarksSeen: [],
};

describe("onboarding store", () => {
  // TC-UNIT-ONB-004
  it("blocks a fourth genre and adds a replacement at the end after deselection", () => {
    const store = createOnboardingStore(initial, "vi", vi.fn());
    for (const genre of ["wedding", "yearbook", "portrait"] as const) {
      expect(store.toggleGenre(genre)).toBe(true);
    }
    expect(store.toggleGenre("travel")).toBe(false);
    expect(store.draft.genres).toEqual(["wedding", "yearbook", "portrait"]);
    expect(store.toggleGenre("yearbook")).toBe(true);
    expect(store.toggleGenre("travel")).toBe(true);
    expect(store.draft.genres).toEqual(["wedding", "portrait", "travel"]);
  });

  // TC-UNIT-ONB-007
  it("uses the genre suggestion until a skill is chosen, then saves and restores that skill", async () => {
    const write = vi.fn<(state: OnboardingState_Serialize) => Promise<void>>().mockResolvedValue(undefined);
    const store = createOnboardingStore({ ...initial, genres: ["studio"] }, "en", write);
    expect(store.level).toBe("advanced");
    store.draft.skill = "beginner";
    expect(store.level).toBe("oneclick");
    store.draft.gpu = { verdict: "cpu", backend: "cpu", warp: false, ai: "unknown", checkedAt: "2026-12-25T00:00:00Z" };
    await Promise.all([store.finish(false), store.finish(false)]);
    expect(write).toHaveBeenCalledExactlyOnceWith({
      ...initial, setupVersion: 1, genres: ["studio"], skill: "beginner", gpu: store.draft.gpu,
    });
    expect(createOnboardingStore(store.state, "en", write).draft).toMatchObject({
      locale: "en", skill: "beginner", gpu: store.draft.gpu,
    });
  });

  // TC-UNIT-ONB-007
  it("defaults to basic and can retry a failed save without advancing persisted state", async () => {
    const write = vi.fn<(state: OnboardingState_Serialize) => Promise<void>>()
      .mockRejectedValueOnce(new Error("write failed"))
      .mockResolvedValueOnce(undefined);
    const store = createOnboardingStore(initial, "vi", write);
    expect(store.level).toBe("basic");
    await expect(store.finish(false)).rejects.toThrow("write failed");
    expect(store.state.setupVersion).toBeNull();
    await store.finish(false);
    expect(store.state.setupVersion).toBe(1);
  });
});
