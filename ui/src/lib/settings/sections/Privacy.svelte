<!-- Settings > Privacy (SPEC-D06 REQ-D06-04, -12, -19). -->
<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../../help/help.action";
  import { t, tTool } from "../../i18n";
  import { commands, events, type ConsentStatus } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import { settings } from "../store.svelte";

  let status = $state.raw<ConsentStatus>();
  let error = $state<LiteRawError>();

  // Air-gapped makes the effective value false; show the stored choice so it can still be revoked.
  const checked = $derived(status?.airGapped ? !!settings.value?.privacy.crash_reports : !!status?.crash);

  async function load() {
    status = await unwrap(commands.privGetConsent());
  }

  async function save(input: HTMLInputElement) {
    error = undefined;
    try {
      await unwrap(commands.privSetConsent(false, input.checked, "settings"));
      await load();
    } catch (cause) {
      if (!(cause instanceof LiteRawError)) throw cause;
      error = cause;
      input.checked = checked;
    }
  }

  onMount(() => {
    void load().catch(console.warn);
    const changed = events.settingsChanged.listen(() => void load().catch(console.warn));
    changed.catch(console.warn);
    return () => void changed.then((stop) => stop()).catch(console.warn);
  });
</script>

<div class="privacy">
  <div id="privacy-data">
    <p>{t("common.privacy.send_list")}</p>
    <p>{t("common.privacy.never_send_list")}</p>
  </div>
  {#if status?.crashAvailable}
    <label>
      <input
        type="checkbox"
        {checked}
        aria-describedby="privacy-data"
        data-help-key="common.settings.privacy.crash_reports"
        {@attach (node) => help(node, "common.settings.privacy.crash_reports").destroy}
        onchange={({ currentTarget }) => save(currentTarget)}
      />
      {tTool("common.settings.privacy.crash_reports", "label")}
    </label>
  {:else if status}
    <p>{t("common.privacy.crash_unavailable")}</p>
  {/if}
  {#if status?.airGapped}<p role="status">{t("common.privacy.air_gapped_note")}</p>{/if}
  <p>{t("common.privacy.telemetry_unavailable")}</p>
  <p>{t("common.privacy.transfer_notice")}</p>
  <p>{t("common.privacy.retention")}</p>
  <p>{t("common.privacy.legal_basis")}</p>
  {#if error}<p role="alert">{error.toMessage(t)}</p>{/if}
</div>

<style>
  .privacy {
    max-width: 40rem;
  }
</style>
