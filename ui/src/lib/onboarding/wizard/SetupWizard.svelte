<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { help } from "../../help/help.action";
  import { locale, setLocale, t, tTool } from "../../i18n";
  import { commands, type AiRuntimeDto_Serialize, type Locale, type OnboardingState_Serialize } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import { setSettings } from "../../settings/store.svelte";
  import { dialogs } from "../../shell/hosts/DialogHost.svelte";
  import type { UiLevel } from "../../shell/registry/panels";
  import { mapGenres } from "../genre/mapping";
  import { classifyGpu } from "../gpu/classify";
  import { createOnboardingStore } from "../state.svelte";
  import type { SkillLevel } from "../types";
  import DoneStep from "./DoneStep.svelte";
  import GenreStep from "./GenreStep.svelte";
  import GpuStep from "./GpuStep.svelte";
  import LanguageStep from "./LanguageStep.svelte";
  import LevelStep from "./LevelStep.svelte";

  interface Props {
    initial: OnboardingState_Serialize;
    osLocale?: string;
    onfinish: (state: OnboardingState_Serialize) => void;
    onstarttour?: () => void;
  }
  let { initial, osLocale, onfinish, onstarttour }: Props = $props();

  const LEVEL_TO_SKILL: Record<UiLevel, SkillLevel> = {
    oneclick: "beginner",
    basic: "hobbyist",
    advanced: "pro",
  };
  const SELFTEST_TIMEOUT_MS = 5000;
  const SELFTEST_BUDGET_MS = 2000;

  // Fresh setup always starts on product default "vi" (REQ-U07-07); reopening keeps current locale.
  const initialLocale: Locale = (() => {
    const start: Locale = initial.setupVersion === null ? "vi" : (locale.current === "en" ? "en" : "vi");
    return start;
  })();

  const store = createOnboardingStore(
    (() => initial)(),
    initialLocale,
    async (next) => {
      await unwrap(commands.onboardingSetState(next));
    },
  );

  type Step = 0 | 1 | 2 | 3 | "done";
  let step = $state<Step>(0);
  let hasSamples = $state(false);
  let safeMode = $state(false);
  let gpuRunning = $state(false);
  let saving = $state(false);
  let checkGen = 0;
  let activeTimer: ReturnType<typeof setTimeout> | undefined;
  let dialogEl: HTMLDivElement | undefined;
  let titleEl: HTMLHeadingElement | undefined;

  const suggestedSkill = $derived(LEVEL_TO_SKILL[mapGenres(store.draft.genres).suggestedLevel]);

  const stepTitleKey = $derived(
    step === 0
      ? "common.onboarding.choose_language"
      : step === 1
        ? "common.onboarding.choose_genre"
        : step === 2
          ? "common.onboarding.gpu_check"
          : step === 3
            ? "common.onboarding.level_question"
            : "common.onboarding.done_title",
  );

  async function runGpuCheck() {
    const gen = ++checkGen;
    clearTimeout(activeTimer);
    gpuRunning = true;

    try {
      const appState = await unwrap(commands.appGetState()).catch(() => null);
      if (gen !== checkGen) return;
      if (appState?.safeMode) {
        safeMode = true;
        store.draft.gpu = classifyGpu("unknown", null, new Date().toISOString());
        gpuRunning = false;
        return;
      }

      const aiPromise: Promise<Pick<AiRuntimeDto_Serialize, "initialized" | "provider"> | null> =
        unwrap(commands.aiGetRuntime()).catch(() => null);

      const selftestPromise = unwrap(commands.appGpuSelftest(SELFTEST_BUDGET_MS));
      const timeoutPromise = new Promise<"timeout">((resolve) => {
        activeTimer = setTimeout(() => resolve("timeout"), SELFTEST_TIMEOUT_MS);
      });

      const outcome = await Promise.race([
        selftestPromise.then(
          (value) => ({ kind: "ok" as const, value }),
          (error: unknown) => ({ kind: "err" as const, error }),
        ),
        timeoutPromise.then(() => ({ kind: "timeout" as const })),
      ]);
      clearTimeout(activeTimer);
      activeTimer = undefined;
      if (gen !== checkGen) return;

      const ai = await Promise.race([aiPromise, Promise.resolve(null)]);
      if (gen !== checkGen) return;
      const now = new Date().toISOString();

      if (outcome.kind === "timeout") {
        console.warn("onboarding: gpu selftest timed out");
        store.draft.gpu = classifyGpu("unknown", ai, now);
      } else if (outcome.kind === "err") {
        const code = outcome.error instanceof LiteRawError ? outcome.error.ipc.code : "E_UNKNOWN";
        if (code === "E_GPU_UNAVAILABLE") {
          store.draft.gpu = classifyGpu("unavailable", ai, now);
        } else {
          console.warn("onboarding: gpu selftest failed", code);
          store.draft.gpu = classifyGpu("unknown", ai, now);
        }
      } else {
        store.draft.gpu = classifyGpu(outcome.value, ai, now);
      }
    } finally {
      if (gen === checkGen) gpuRunning = false;
    }
  }

  onMount(() => {
    void unwrap(commands.samplesList())
      .then((list) => { hasSamples = list.length > 0; })
      .catch(() => { hasSamples = false; });
    void runGpuCheck();
    titleEl?.focus();
  });

  onDestroy(() => {
    checkGen++;
    clearTimeout(activeTimer);
  });

  async function selectLocale(next: Locale) {
    store.draft.locale = next;
    await setLocale(next);
  }

  async function goTo(nextStep: Step) {
    step = nextStep;
    await tick();
    titleEl?.focus();
  }

  async function commit(skipped: boolean) {
    if (saving) return;
    saving = true;
    try {
      if (skipped) {
        if (step === 0) {
          store.draft.locale = "vi";
          if (locale.current !== "vi") await setLocale("vi");
        }
        if (step === 0 || step === 1) {
          store.draft.genres = [];
        }
        if (step !== "done") {
          store.draft.skill = "hobbyist";
        }
      } else if (locale.current !== store.draft.locale) {
        await setLocale(store.draft.locale);
      }

      // Plan §2.3 write order: settings_set -> onboarding_set_state -> onboarding_finished.
      const { profiles } = mapGenres(store.draft.genres);
      await setSettings({
        ui: { level: store.level },
        context: { suggested_profiles: profiles },
      });
      await store.finish(skipped);
      window.dispatchEvent(new CustomEvent("onboarding_finished"));

      if (skipped || !hasSamples) {
        onfinish(store.state);
      } else {
        await goTo("done");
      }
    } catch (error) {
      console.warn("onboarding: failed to save", error);
    } finally {
      saving = false;
    }
  }

  async function next() {
    if (saving || step === "done") return;
    if (step < 3) {
      await goTo((step + 1) as Step);
    } else {
      await commit(false);
    }
  }

  async function back() {
    if (saving || step === "done" || step === 0) return;
    await goTo((step - 1) as Step);
  }

  async function requestSkip() {
    if (saving || step === "done") return;
    const confirmed = await dialogs.confirm({
      titleKey: "common.onboarding.skip_setup.label",
      bodyKey: "common.onboarding.skip_confirm",
      primaryKey: "common.button.skip",
      cancelKey: "common.button.cancel",
    });
    if (confirmed) await commit(true);
  }

  function focusables(): HTMLElement[] {
    if (!dialogEl) return [];
    return [...dialogEl.querySelectorAll<HTMLElement>(
      'button:not([disabled]), [href], input:not([disabled]), [tabindex]:not([tabindex="-1"])',
    )];
  }

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      if (step === "done") onfinish(store.state);
      else void requestSkip();
    } else if (event.key === "Tab") {
      const items = focusables();
      if (!items.length) return;
      event.preventDefault();
      const at = items.indexOf(document.activeElement as HTMLElement);
      const idx = at < 0 ? (event.shiftKey ? items.length - 1 : 0) : (at + (event.shiftKey ? -1 : 1) + items.length) % items.length;
      items[idx]?.focus();
    } else if (event.key === "Enter" && step !== "done") {
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest("[data-wizard-local]")) return;
      event.preventDefault();
      void next();
    }
  }
</script>

<div class="backdrop" role="presentation">
  <div
    class="dialog"
    bind:this={dialogEl}
    role="dialog"
    aria-modal="true"
    aria-labelledby="wizard-step-title"
    tabindex="-1"
    {onkeydown}
  >
    <header class="head">
      <p class="welcome">{t("common.onboarding.welcome")}</p>
      {#if step !== "done"}
        <p class="progress" aria-live="polite">
          {t("common.onboarding.step_progress", { n: step + 1, total: 4 })}
        </p>
      {/if}
      <h2 id="wizard-step-title" bind:this={titleEl} tabindex="-1">{t(stepTitleKey)}</h2>
    </header>

    <div class="body">
      {#if step === 0}
        <LanguageStep selected={store.draft.locale} {osLocale} onselect={selectLocale} />
      {:else if step === 1}
        <GenreStep selected={store.draft.genres} ontoggle={(g) => store.toggleGenre(g)} />
      {:else if step === 2}
        <GpuStep
          result={store.draft.gpu}
          running={gpuRunning}
          {safeMode}
          onrecheck={() => void runGpuCheck()}
        />
      {:else if step === 3}
        <LevelStep
          selected={store.draft.skill}
          suggested={suggestedSkill}
          onselect={(skill) => (store.draft.skill = skill)}
        />
      {:else}
        <DoneStep
          {hasSamples}
          onstarttour={() => {
            onfinish(store.state);
            onstarttour?.();
          }}
          onclose={() => onfinish(store.state)}
        />
      {/if}
    </div>

    {#if step !== "done"}
      <footer class="foot">
        <button
          type="button"
          class="skip"
          data-wizard-local
          data-help-key="common.onboarding.skip_setup"
          use:help={"common.onboarding.skip_setup"}
          disabled={saving}
          onclick={() => void requestSkip()}>{tTool("common.onboarding.skip_setup", "label")}</button
        >
        <div class="nav">
          {#if step > 0}
            <button
              type="button"
              data-wizard-local
              data-help-key="common.button.back"
              disabled={saving}
              onclick={() => void back()}>{t("common.button.back")}</button
            >
          {/if}
          <button
            type="button"
            class="primary"
            data-help-key="common.onboarding.next"
            use:help={"common.onboarding.next"}
            disabled={saving}
            onclick={() => void next()}>{tTool("common.onboarding.next", "label")}</button
          >
        </div>
      </footer>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.6);
  }
  .dialog {
    width: min(36rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  .welcome {
    margin: 0;
    font-size: var(--fs-sm);
    color: var(--text-muted);
  }
  .progress {
    margin: var(--sp-1) 0;
    font-size: var(--fs-sm);
    color: var(--accent);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-xl);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .nav {
    display: flex;
    gap: var(--sp-2);
  }
  .primary {
    background: var(--accent);
    color: var(--text-on-accent, #fff);
  }
</style>
