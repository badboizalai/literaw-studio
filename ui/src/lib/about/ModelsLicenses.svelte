<!-- About → AI models & licences (REQ-M02-21). A release lock only embeds `ship: true` entries
     (literaw-ai/build.rs), so every model `ai_models_list` returns is listed. -->
<script lang="ts">
  import { onMount } from "svelte";
  import meta from "../../../../locales/_meta.json";
  import { locale, t } from "../i18n";
  import { formatBytes } from "../i18n/format";
  import { commands, type AiModelDto } from "../ipc/bindings";
  import { LiteRawError, unwrap } from "../ipc/client";

  let models = $state.raw<AiModelDto[]>();
  let error = $state.raw<LiteRawError>();

  onMount(
    () =>
      void unwrap(commands.aiModelsList()).then(
        (list) => (models = list),
        (e) => (e instanceof LiteRawError ? (error = e) : console.warn(e)),
      ),
  );

  const columns = [
    "col_model",
    "col_version",
    "col_size",
    "col_state",
    "col_license_code",
    "col_license_weights",
    "col_license_dataset",
    "attribution",
  ] as const;
</script>

<div class="scroll">
  {#if error}
    <p role="alert">{error.toMessage(t)}</p>
  {:else if models?.length === 0}
    <p>{t("common.about.models.empty")}</p>
  {:else if models}
    <table>
      <caption>{t("common.about.models.title")}</caption>
      <thead>
        <tr>
          {#each columns as column (column)}
            <th scope="col">{t(`common.about.models.${column}`)}</th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each models as m (m.id)}
          <tr>
            <th scope="row">{m.id}</th>
            <td>{m.version}</td>
            <td>{formatBytes(m.sizeBytes, meta[locale.current as keyof typeof meta].intl)}</td>
            <td>{t(`common.about.models.state_${m.state}`)}</td>
            <td>{m.licenses.code ?? "—"}</td>
            <td>{m.licenses.weights ?? "—"}</td>
            <td>{m.licenses.dataset ?? "—"}</td>
            <td>{m.attribution ?? "—"}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>

<style>
  .scroll {
    max-width: 100%;
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    color: var(--text-primary);
  }
  caption {
    text-align: left;
    margin-bottom: var(--sp-2);
  }
  th,
  td {
    padding: var(--sp-1) var(--sp-2);
    text-align: left;
    vertical-align: top;
    border-bottom: 1px solid var(--text-primary);
  }
</style>
