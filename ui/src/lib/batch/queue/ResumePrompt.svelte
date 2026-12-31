<script lang="ts">
  import { onMount } from "svelte";
  import { help } from "../../help/help.action";
  import { t } from "../../i18n";
  import { commands, type JobId } from "../../ipc/bindings";
  import { LiteRawError, unwrap } from "../../ipc/client";
  import { showIpcError } from "../../shell/hosts/showIpcError";

  let { onview }: { onview: () => void } = $props();

  // Paused exports found when the app opens; none runs without an answer (REQ-U08-23).
  let pending = $state.raw<JobId[]>([]);

  function fail(error: unknown) {
    if (error instanceof LiteRawError) showIpcError(error.ipc);
    else console.warn(error);
  }

  onMount(() => {
    void unwrap(commands.expQueueList())
      .then((reply) => {
        pending = reply.jobs.filter((j) => j.kind.startsWith("export.") && j.state === "paused").map((j) => j.jobId);
      })
      .catch(console.warn);
  });

  async function answer(command: typeof commands.expResume) {
    const ids = pending;
    pending = [];
    for (const id of ids) await unwrap(command(id)).catch(fail);
  }

  function view() {
    pending = [];
    onview();
  }

  // Keys stay inside the dialog so shell shortcuts (F6, ...) cannot act behind it.
  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      pending = [];
    } else if (event.key === "Tab") {
      event.preventDefault();
      const all = [...event.currentTarget.querySelectorAll("button")];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      all.at((at + (event.shiftKey ? -1 : 1)) % all.length)?.focus();
    }
  }

  function initialFocus(node: HTMLElement) {
    node.querySelector("button")?.focus();
  }
</script>

{#snippet choice(name: "resume" | "view" | "discard", run: () => void)}
  {const tool = $derived(`batch.queue.${name}` as const)}
  <button type="button" data-help-key={tool} {@attach (node) => help(node, tool).destroy} onclick={run}>
    {t(`batch.queue.${name}.label`)}
  </button>
{/snippet}

{#if pending.length}
  <!-- preventDefault: clicking outside the buttons must not move focus out of the dialog. -->
  <div class="backdrop" role="presentation" onmousedown={(e) => e.preventDefault()}>
    <div
      class="dialog"
      role="alertdialog"
      tabindex="-1"
      aria-modal="true"
      aria-labelledby="resume-title"
      aria-describedby="resume-body"
      {onkeydown}
      {@attach initialFocus}
    >
      <h2 id="resume-title">{t("common.queue.resume_prompt.title", { count: pending.length })}</h2>
      <p id="resume-body">{t("common.queue.resume_prompt.body")}</p>
      <div class="actions">
        {@render choice("resume", () => void answer(commands.expResume))}
        {@render choice("view", view)}
        {@render choice("discard", () => void answer(commands.expQueueDiscard))}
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
    max-width: 28rem;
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
  }
</style>
