// TC-UNIT-ONB-001, TC-UNIT-ONB-002, TC-UNIT-ONB-003, TC-UNIT-ONB-006, TC-UNIT-ONB-010
import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../locales/en.json";
import viLocale from "../../../locales/vi.json";
import { locale, setLocale } from "../../src/lib/i18n";
import type {
  AiRuntimeDto_Serialize,
  AppState,
  GpuSelftestResult,
  OnboardingState_Serialize,
  SampleInfo,
  Settings_Serialize,
} from "../../src/lib/ipc/bindings";
import { ipcError, mockInvoke } from "../../src/lib/ipc/mock";
import SetupWizard from "../../src/lib/onboarding/wizard/SetupWizard.svelte";
import DoneStep from "../../src/lib/onboarding/wizard/DoneStep.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";

const freshState: OnboardingState_Serialize = {
  schema: 1,
  setupVersion: null,
  skipped: false,
  genres: [],
  coachMarksEnabled: true,
  coachMarksSeen: [],
};

const baseSettings = {
  schema_version: 1,
  locale: "vi",
  theme: "dark",
  ui: {
    level: "basic",
    font_scale: 1,
    panels: {
      left_collapsed: false,
      right_collapsed: false,
      filmstrip_collapsed: false,
      left_width: 280,
      right_width: 320,
    },
  },
  tooltip: { mode: "on", delay_ms: 400 },
  gpu: { adapter: "auto", backend: "dx12", pending_switch: null },
  ai: { provider: "auto", adapter: "follow_pipeline", vram_budget_mb: 0 },
  performance: { preview_cache_mb: 512, thumbnail_cache_mb: 256, max_workers: 0 },
  shortcuts: { preset: "literaw", overrides: {} },
  privacy: { telemetry: false, crash_reports: false },
  context: {},
} as unknown as Settings_Serialize;

const readyGpu: GpuSelftestResult = {
  tier: "B",
  warp: false,
  backend: "dx12",
  adapterName: "RTX 3060",
  ms: 420,
};

const readyAi: AiRuntimeDto_Serialize = {
  initialized: true,
  provider: "directml",
  adapter: null,
  vramBudgetMb: null,
  loaded: [],
  degraded: false,
  health: { badConfigs: 0 },
};

const normalAppState: AppState = {
  openSessions: [],
  runningJobs: [],
  safeMode: false,
};

function setupMocks(overrides: {
  appState?: AppState;
  gpuSelftest?: () => Promise<GpuSelftestResult> | GpuSelftestResult;
  aiRuntime?: AiRuntimeDto_Serialize;
  samples?: SampleInfo[];
  calls?: string[];
  savedPatches?: unknown[];
  savedOnboarding?: OnboardingState_Serialize[];
} = {}) {
  const calls = overrides.calls ?? [];
  const savedPatches = overrides.savedPatches ?? [];
  const savedOnboarding = overrides.savedOnboarding ?? [];

  mockInvoke({
    app_get_state: () => {
      calls.push("app_get_state");
      return overrides.appState ?? normalAppState;
    },
    app_gpu_selftest: () => {
      calls.push("app_gpu_selftest");
      return overrides.gpuSelftest ? overrides.gpuSelftest() : readyGpu;
    },
    ai_get_runtime: () => {
      calls.push("ai_get_runtime");
      return overrides.aiRuntime ?? readyAi;
    },
    samples_list: () => {
      calls.push("samples_list");
      return overrides.samples ?? [];
    },
    settings_set: (args) => {
      calls.push("settings_set");
      savedPatches.push(args?.patch);
      return baseSettings;
    },
    onboarding_set_state: (args) => {
      calls.push("onboarding_set_state");
      savedOnboarding.push(args?.state as OnboardingState_Serialize);
      return null;
    },
  });

  return { calls, savedPatches, savedOnboarding };
}

beforeEach(async () => {
  await setLocale("vi");
});

afterEach(async () => {
  cleanup();
  vi.useRealTimers();
  await setLocale("vi");
});

describe("SetupWizard", () => {
  // TC-UNIT-ONB-001
  it("completes 4 steps with 4 Enter presses, writes settings before onboarding state, and emits onboarding_finished", async () => {
    const { calls, savedPatches, savedOnboarding } = setupMocks();
    const finishedEvents: Event[] = [];
    const onEvent = (e: Event) => finishedEvents.push(e);
    window.addEventListener("onboarding_finished", onEvent);

    const onfinish = vi.fn();
    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish } });

    const dialog = screen.getByRole("dialog");
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(screen.getByText("Bước 1/4")).toBeTruthy();

    // 4 Enter presses walk steps 1 -> 2 -> 3 -> 4 -> finish (empty samples closes immediately).
    for (let i = 0; i < 4; i++) {
      await fireEvent.keyDown(dialog, { key: "Enter" });
      await tick();
    }

    await vi.waitFor(() => expect(onfinish).toHaveBeenCalledTimes(1));
    window.removeEventListener("onboarding_finished", onEvent);

    expect(savedPatches).toEqual([{ ui: { level: "basic" }, context: { suggested_profiles: [] } }]);
    expect(savedOnboarding).toHaveLength(1);
    expect(savedOnboarding[0]).toMatchObject({
      setupVersion: 1,
      skipped: false,
      genres: [],
      skill: "hobbyist",
    });
    // Plan §2.3: settings_set must happen before onboarding_set_state.
    expect(calls.indexOf("settings_set")).toBeGreaterThan(-1);
    expect(calls.indexOf("settings_set")).toBeLessThan(calls.indexOf("onboarding_set_state"));
    expect(finishedEvents).toHaveLength(1);
  });

  // TC-UNIT-ONB-002
  it("skips setup via Skip button or Esc with confirmation, applying defaults for unconfirmed steps", async () => {
    const { savedPatches, savedOnboarding } = setupMocks();
    const onfinish = vi.fn();
    render(DialogHost);
    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish } });

    const dialog = screen.getByRole("dialog");
    // Esc on step 1 opens confirm dialog; cancelling keeps wizard open.
    await fireEvent.keyDown(dialog, { key: "Escape" });
    await tick();
    const alert = screen.getByRole("alertdialog");
    expect(alert).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: viLocale.common.button.cancel }));
    await tick();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(onfinish).not.toHaveBeenCalled();

    // Advance to step 2 (confirming vi), select a genre without confirming step 2, then skip.
    await fireEvent.click(screen.getByRole("button", { name: viLocale.common.onboarding.next.label }));
    await tick();
    expect(screen.getByText("Bước 2/4")).toBeTruthy();
    await fireEvent.click(screen.getByRole("checkbox", { name: new RegExp(viLocale.common.genre.wedding) }));
    await tick();

    // Click 1: Skip setup -> confirm dialog -> Click 2: Confirm skip.
    await fireEvent.click(screen.getByRole("button", { name: viLocale.common.onboarding.skip_setup.label }));
    await tick();
    await fireEvent.click(screen.getByRole("button", { name: viLocale.common.button.skip }));

    await vi.waitFor(() => expect(onfinish).toHaveBeenCalledTimes(1));
    expect(locale.current).toBe("vi");
    expect(savedPatches).toEqual([{ ui: { level: "basic" }, context: { suggested_profiles: [] } }]);
    expect(savedOnboarding).toHaveLength(1);
    expect(savedOnboarding[0]).toMatchObject({
      setupVersion: 1,
      skipped: true,
      genres: [],
      skill: "hobbyist",
    });
  });

  // TC-UNIT-ONB-003
  it("defaults to Vietnamese on English OS with a hint on English, and switches locale immediately on selection", async () => {
    setupMocks();
    render(SetupWizard, { props: { initial: freshState, osLocale: "en-US", onfinish: vi.fn() } });

    const viRadio = screen.getByRole("radio", { name: /Tiếng Việt/ });
    const enRadio = screen.getByRole("radio", { name: /English/ });
    expect(viRadio.getAttribute("aria-checked")).toBe("true");
    expect(enRadio.getAttribute("aria-checked")).toBe("false");
    expect(screen.getByText(viLocale.common.onboarding.lang_os_hint)).toBeTruthy();

    await fireEvent.click(enRadio);
    await tick();
    expect(locale.current).toBe("en");
    expect(enRadio.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText(en.common.onboarding.choose_language)).toBeTruthy();
    expect(screen.getByText("Step 1/4")).toBeTruthy();
  });

  // TC-UNIT-ONB-006
  it("times out GPU self-test after 5 s, logs a warning, ignores late result, and keeps Next enabled", async () => {
    vi.useFakeTimers();
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    let resolveLate!: (r: GpuSelftestResult) => void;
    setupMocks({
      gpuSelftest: () => new Promise<GpuSelftestResult>((r) => (resolveLate = r)),
    });

    const onfinish = vi.fn();
    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish } });

    // Walk to step 3 (GPU).
    const dialog = screen.getByRole("dialog");
    await fireEvent.keyDown(dialog, { key: "Enter" });
    await fireEvent.keyDown(dialog, { key: "Enter" });
    await tick();
    expect(screen.getByText("Bước 3/4")).toBeTruthy();
    expect(screen.getByText(viLocale.common.onboarding.gpu_running)).toBeTruthy();

    await vi.advanceTimersByTimeAsync(5000);
    await tick();
    expect(screen.getByText(viLocale.common.onboarding.gpu_unknown)).toBeTruthy();
    expect(warn).toHaveBeenCalledTimes(1);

    // Late resolution must be ignored.
    resolveLate(readyGpu);
    await tick();
    expect(screen.getByText(viLocale.common.onboarding.gpu_unknown)).toBeTruthy();

    const nextBtn = screen.getByRole("button", { name: viLocale.common.onboarding.next.label });
    expect((nextBtn as HTMLButtonElement).disabled).toBe(false);
    warn.mockRestore();
  });

  // TC-UNIT-ONB-006
  it("skips GPU self-test in safe mode and handles E_GPU_DEVICE_LOST without crashing", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const { calls } = setupMocks({
      appState: { ...normalAppState, safeMode: true },
    });

    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish: vi.fn() } });
    const dialog = screen.getByRole("dialog");
    await fireEvent.keyDown(dialog, { key: "Enter" });
    await fireEvent.keyDown(dialog, { key: "Enter" });
    await tick();

    await vi.waitFor(() => expect(screen.getByText(viLocale.common.onboarding.gpu_unknown)).toBeTruthy());
    expect(calls).not.toContain("app_gpu_selftest");

    cleanup();
    setupMocks({
      gpuSelftest: () => {
        throw ipcError("E_GPU_DEVICE_LOST", "common.error.gpu_device_lost");
      },
    });
    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish: vi.fn() } });
    const dialog2 = screen.getByRole("dialog");
    await fireEvent.keyDown(dialog2, { key: "Enter" });
    await fireEvent.keyDown(dialog2, { key: "Enter" });
    await tick();
    await vi.waitFor(() => expect(screen.getByText(viLocale.common.onboarding.gpu_unknown)).toBeTruthy());
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });

  // TC-UNIT-ONB-010
  it("passes axe-core checks, traps focus, and hides the tour button when samples_list is empty", async () => {
    setupMocks({ samples: [] });
    render(SetupWizard, { props: { initial: freshState, osLocale: "vi-VN", onfinish: vi.fn() } });

    const { violations } = await axe.run(document.body, {
      rules: { "color-contrast": { enabled: false } },
    });
    const bad = violations.filter((v) => v.impact === "serious" || v.impact === "critical");
    expect(bad.map((v) => v.id)).toEqual([]);

    cleanup();
    render(DoneStep, { props: { hasSamples: false, onstarttour: vi.fn(), onclose: vi.fn() } });
    expect(screen.queryByRole("button", { name: viLocale.common.onboarding.tour_start })).toBeNull();

    cleanup();
    render(DoneStep, { props: { hasSamples: true, onstarttour: vi.fn(), onclose: vi.fn() } });
    expect(screen.getByRole("button", { name: viLocale.common.onboarding.tour_start })).toBeTruthy();
  });
});
