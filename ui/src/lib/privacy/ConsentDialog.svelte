<!-- First-run consent (SPEC-D06 REQ-D06-03): after the setup wizard, everything off, "Later" is the default. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { help } from "../help/help.action";
  import { t, tTool } from "../i18n";
  import { commands, events } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";
  import { showIpcError } from "../shell/hosts/showIpcError";
  import { openedByHost } from "../shell/openPaths";

  let shown = $state(false);
  let crash = $state(false);
  let busy = $state(false);
  let deferred = false;
  let opener: Element | null = null;

  async function check() {
    const { needsPrompt } = await unwrap(commands.privGetConsent());
    // Opened with files: ask on the next start instead.
    if (!needsPrompt || shown || deferred || openedByHost) return;
    opener = document.activeElement;
    shown = true;
  }

  async function close() {
    shown = false;
    await tick();
    if (opener instanceof HTMLElement) opener.focus();
  }

  async function answer(enable: boolean, save: boolean) {
    if (busy) return;
    busy = true;
    try {
      await unwrap(commands.privSetConsent(false, enable, "first_run_dialog"));
      await close();
    } catch (error) {
      if (error instanceof LiteRawError) showIpcError(error.ipc);
      else console.warn(error);
      // A failed grant stays open with the switch off; "Later" must never trap the user.
      if (save) crash = false;
      else await close();
    } finally {
      busy = false;
    }
  }

  const later = () => answer(false, false);

  // Keys stay inside the dialog so shell shortcuts cannot act behind it.
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape" || (event.key === "Enter" && event.target instanceof HTMLInputElement)) {
      event.preventDefault();
      void later();
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...event.currentTarget.querySelectorAll<HTMLElement>("input, summary, button")];
      const at = all.indexOf(document.activeElement as HTMLElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }

  onMount(() => {
    const run = () => void check().catch(console.warn);
    const opened = events.appOpenPaths.listen(() => {
      deferred = true;
      if (shown) void close();
    });
    opened.catch(console.warn);
    window.addEventListener("onboarding_finished", run);
    void unwrap(commands.onboardingGetState())
      .then((state) => {
        if (state.setupVersion !== null) run();
      })
      .catch(console.warn);
    return () => {
      window.removeEventListener("onboarding_finished", run);
      void opened.then((stop) => stop()).catch(console.warn);
    };
  });
</script>

{#if shown}
  <div class="backdrop" role="presentation">
    <div class="dialog" role="dialog" tabindex="-1" aria-modal="true" aria-labelledby="consent-title" {onkeydown}>
      <h2 id="consent-title">{t("common.privacy.dialog_title")}</h2>
      <p>{t("common.privacy.dialog_body")}</p>
      <div id="consent-data">
        <p>{t("common.privacy.send_list")}</p>
        <p>{t("common.privacy.never_send_list")}</p>
      </div>
      <label>
        <input
          type="checkbox"
          bind:checked={crash}
          aria-describedby="consent-data"
          data-help-key="common.settings.privacy.crash_reports"
          {@attach (node) => help(node, "common.settings.privacy.crash_reports").destroy}
        />
        {tTool("common.settings.privacy.crash_reports", "label")}
      </label>
      <p>{t("common.privacy.telemetry_unavailable")}</p>
      <details>
        <summary data-help-key="common.privacy.policy_link">{t("common.privacy.policy_link")}</summary>
        <p>{t("common.privacy.transfer_notice")}</p>
        <p>{t("common.privacy.retention")}</p>
        <p>{t("common.privacy.legal_basis")}</p>
      </details>
      <div class="actions">
        <button type="button" data-help-key="common.privacy.later" disabled={busy} onclick={later} {@attach (node) => node.focus()}
          >{t("common.privacy.later")}</button
        >
        <button type="button" data-help-key="common.privacy.save" disabled={busy} onclick={() => answer(crash, true)}
          >{t("common.privacy.save")}</button
        >
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.5);
    z-index: 100;
  }
  .dialog {
    width: min(36rem, 92vw);
    max-height: 90vh;
    overflow: auto;
    padding: var(--sp-5);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
  }
  h2 {
    margin-top: 0;
    font-size: var(--fs-xl);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
</style>
