// Lazy onboarding entry point (REQ-U07-01, REQ-U07-02, REQ-U07-25).
// Keep this module free of static wizard imports so completed users never load wizard code.
import type { Component } from "svelte";
import { commands, type OnboardingState_Serialize } from "../ipc/bindings";
import { unwrap } from "../ipc/client";
import type { ActiveCoach } from "./coach/coachmarks";
import type { CoachPrefs } from "./coach/scheduler";

export type OnboardingMode = "idle" | "wizard" | "banner";

export interface WizardProps {
  initial: OnboardingState_Serialize;
  osLocale?: string;
  onfinish: (state: OnboardingState_Serialize) => void;
  onstarttour?: () => void;
}

export interface BannerProps {
  onopen: () => void;
  ondismiss: () => void;
}

export interface BootOnboardingOptions {
  getState?: () => Promise<OnboardingState_Serialize>;
  loadWizard?: () => Promise<{ default: Component<WizardProps> }>;
  loadBanner?: () => Promise<{ default: Component<BannerProps> }>;
  onChange?: () => void;
}

export interface OnboardingController {
  readonly mode: OnboardingMode;
  readonly state: OnboardingState_Serialize | null;
  readonly Wizard: Component<WizardProps> | null;
  readonly Banner: Component<BannerProps> | null;
  readonly ready: Promise<void>;
  onOpenPaths(): Promise<void>;
  openWizard(): Promise<void>;
  finish(next: OnboardingState_Serialize): void;
  dismissBanner(): void;
}

export function bootOnboarding(options: BootOnboardingOptions = {}): OnboardingController {
  const getState = options.getState ?? (() => unwrap(commands.onboardingGetState()));
  const loadWizard = options.loadWizard ?? (() => import("./wizard/SetupWizard.svelte"));
  const loadBanner = options.loadBanner ?? (() => import("./wizard/QuickSetupBanner.svelte"));
  const notify = () => options.onChange?.();

  let mode: OnboardingMode = "idle";
  let state: OnboardingState_Serialize | null = null;
  let Wizard: Component<WizardProps> | null = null;
  let Banner: Component<BannerProps> | null = null;
  let openedPathsEarly = false;

  async function showWizard() {
    Wizard ??= (await loadWizard()).default;
    // If open-paths arrived while the chunk was loading, collapse to banner instead.
    if (openedPathsEarly && mode !== "wizard") {
      await showBanner();
      return;
    }
    mode = "wizard";
    notify();
  }

  async function showBanner() {
    Banner ??= (await loadBanner()).default;
    mode = "banner";
    notify();
  }

  const ready = (async () => {
    try {
      const loaded = await getState();
      state = loaded;
      if (loaded.setupVersion !== null) return;
      if (openedPathsEarly) {
        await showBanner();
      } else {
        await showWizard();
      }
    } catch (error) {
      // REQ-U07-01 / contracts §1: read error -> enter app normally, never overwrite state.
      console.warn("onboarding: failed to load state", error);
    }
  })();

  return {
    get mode() { return mode; },
    get state() { return state; },
    get Wizard() { return Wizard; },
    get Banner() { return Banner; },
    ready,
    async onOpenPaths() {
      openedPathsEarly = true;
      if (state && state.setupVersion === null && mode === "wizard") {
        await showBanner();
      }
    },
    async openWizard() {
      openedPathsEarly = false;
      try {
        // Hints may have been reset since boot; the wizard must not write a stale copy back.
        state = await getState();
      } catch (error) {
        console.warn("onboarding: failed to load state", error);
        return;
      }
      Wizard ??= (await loadWizard()).default;
      mode = "wizard";
      notify();
    },
    finish(next: OnboardingState_Serialize) {
      state = next;
      mode = "idle";
      notify();
    },
    dismissBanner() {
      if (mode === "banner") {
        mode = "idle";
        notify();
      }
    },
  };
}


// Load coaches after onboarding state is available and the shell has mounted.
export function bootCoachMarks(
  onboarding: OnboardingController,
  module: () => string,
  tourActive: () => boolean,
  show: (coach: ActiveCoach | undefined) => void,
  load: (component: typeof import("./coach/CoachMark.svelte").default) => void,
) {
  let stopped = false;
  let prefs: CoachPrefs | undefined;
  let runtime: ReturnType<typeof import("./coach/coachmarks").watchCoachMarks> | undefined;
  const refresh = () => {
    void unwrap(commands.onboardingGetState()).then((next) => {
      if (stopped) return;
      prefs = next;
      if (runtime) runtime.update();
      else void start().catch(console.warn);
    }).catch(console.warn);
  };

  async function start() {
    await onboarding.ready;
    prefs ??= onboarding.state ?? undefined;
    if (stopped || !prefs?.coachMarksEnabled) return;
    const [{ watchCoachMarks }, component] = await Promise.all([
      import("./coach/coachmarks"),
      import("./coach/CoachMark.svelte"),
    ]);
    if (stopped || runtime || !prefs.coachMarksEnabled) return;
    const initial = prefs;
    load(component.default);
    runtime = watchCoachMarks(
      () => prefs ?? initial,
      (next) => {
        prefs = next;
        void unwrap(commands.onboardingGetState()).then((latest) =>
          unwrap(commands.onboardingSetState({ ...latest, ...next })),
        ).catch(console.warn);
      },
      tourActive,
      show,
    );
    runtime.showModule(module());
  }

  const run = () => void start().catch(console.warn);
  const cancelIdle = typeof window.requestIdleCallback === "function"
    ? (() => {
      const idle = window.requestIdleCallback(run, { timeout: 1000 });
      return () => window.cancelIdleCallback(idle);
    })()
    : (() => {
      const timer = setTimeout(run, 0);
      return () => clearTimeout(timer);
    })();
  window.addEventListener("onboarding:coach-reset", refresh);
  return {
    showModule() { runtime?.showModule(module()); },
    setPrefs(next: CoachPrefs) {
      prefs = next;
      if (runtime) runtime.update();
      else void start().catch(console.warn);
    },
    dismiss(disableAll: boolean) { runtime?.dismiss(disableAll); },
    stop() {
      stopped = true;
      cancelIdle();
      window.removeEventListener("onboarding:coach-reset", refresh);
      runtime?.stop();
    },
  };
}
