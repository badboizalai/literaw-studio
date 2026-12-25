// TC-UNIT-ONB-001: boot decision, lazy wizard load, open-paths banner collapse, error resilience.
import { describe, expect, it, vi } from "vitest";
import type { OnboardingState_Serialize } from "../../src/lib/ipc/bindings";
import { bootOnboarding } from "../../src/lib/onboarding";

const freshState: OnboardingState_Serialize = {
  schema: 1,
  setupVersion: null,
  skipped: false,
  genres: [],
  coachMarksEnabled: true,
  coachMarksSeen: [],
};

describe("bootOnboarding", () => {
  // TC-UNIT-ONB-001
  it("loads the wizard lazily only when setupVersion is null", async () => {
    const loadWizard = vi.fn(async () => ({ default: {} as never }));
    const loadBanner = vi.fn(async () => ({ default: {} as never }));

    const doneCtrl = bootOnboarding({
      getState: async () => ({ ...freshState, setupVersion: 1 }),
      loadWizard,
      loadBanner,
    });
    await doneCtrl.ready;
    expect(doneCtrl.mode).toBe("idle");
    expect(loadWizard).not.toHaveBeenCalled();
    expect(loadBanner).not.toHaveBeenCalled();

    const freshCtrl = bootOnboarding({
      getState: async () => freshState,
      loadWizard,
      loadBanner,
    });
    await freshCtrl.ready;
    expect(freshCtrl.mode).toBe("wizard");
    expect(loadWizard).toHaveBeenCalledTimes(1);
    expect(loadBanner).not.toHaveBeenCalled();
  });

  // TC-UNIT-ONB-001
  it("stays idle and does not overwrite state when onboarding_get_state fails", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const loadWizard = vi.fn(async () => ({ default: {} as never }));
    const ctrl = bootOnboarding({
      getState: async () => {
        throw new Error("corrupt io");
      },
      loadWizard,
    });
    await ctrl.ready;
    expect(ctrl.mode).toBe("idle");
    expect(loadWizard).not.toHaveBeenCalled();
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });

  // TC-UNIT-ONB-001 (REQ-U07-02, AC-U07-02)
  it("collapses an open wizard to the quick-setup banner on open-paths and reopens on click", async () => {
    const loadWizard = vi.fn(async () => ({ default: {} as never }));
    const loadBanner = vi.fn(async () => ({ default: {} as never }));
    const ctrl = bootOnboarding({
      getState: async () => freshState,
      loadWizard,
      loadBanner,
    });
    await ctrl.ready;
    expect(ctrl.mode).toBe("wizard");

    await ctrl.onOpenPaths();
    expect(ctrl.mode).toBe("banner");
    expect(loadBanner).toHaveBeenCalledTimes(1);
    expect(ctrl.state?.setupVersion).toBeNull();

    await ctrl.openWizard();
    expect(ctrl.mode).toBe("wizard");
  });

  // TC-UNIT-ONB-001 (REQ-U07-02)
  it("shows the banner instead of the modal wizard if open-paths arrives before getState resolves", async () => {
    let resolveState!: (s: OnboardingState_Serialize) => void;
    const loadWizard = vi.fn(async () => ({ default: {} as never }));
    const loadBanner = vi.fn(async () => ({ default: {} as never }));
    const ctrl = bootOnboarding({
      getState: () => new Promise<OnboardingState_Serialize>((r) => (resolveState = r)),
      loadWizard,
      loadBanner,
    });

    const openPromise = ctrl.onOpenPaths();
    resolveState(freshState);
    await Promise.all([ctrl.ready, openPromise]);

    expect(ctrl.mode).toBe("banner");
    expect(loadWizard).not.toHaveBeenCalled();
    expect(loadBanner).toHaveBeenCalledTimes(1);
  });
});
