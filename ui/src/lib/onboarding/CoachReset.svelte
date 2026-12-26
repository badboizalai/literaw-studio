<script lang="ts">
  // "Turn hints back on", shared by the launcher and Settings (REQ-U07-14, REQ-U07-20).
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";

  let done = $state(false);
  let error = $state<LiteRawError>();

  async function reset() {
    done = false;
    error = undefined;
    try {
      const state = await unwrap(commands.onboardingGetState());
      await unwrap(commands.onboardingSetState({ ...state, coachMarksEnabled: true, coachMarksSeen: [] }));
      window.dispatchEvent(new Event("onboarding:coach-reset"));
      done = true;
    } catch (cause) {
      if (!(cause instanceof LiteRawError)) throw cause;
      error = cause;
    }
  }
</script>

<button
  type="button"
  data-help-key="common.onboarding.launcher_coach_reset"
  use:help={"common.onboarding.launcher_coach_reset"}
  onclick={reset}>{tTool("common.onboarding.launcher_coach_reset", "label")}</button
>
{#if done}<p role="status">{t("common.onboarding.coach_reset_done")}</p>{/if}
{#if error}<p role="alert">{error.toMessage(t)}</p>{/if}
