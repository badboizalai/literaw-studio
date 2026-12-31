import axe from "axe-core";
import { cleanup, fireEvent, render, waitFor, within } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import QueueView from "../../src/lib/batch/queue/QueueView.svelte";
import ResumePrompt from "../../src/lib/batch/queue/ResumePrompt.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";
import StatusBar from "../../src/lib/shell/StatusBar.svelte";
import { setLocale, t } from "../../src/lib/i18n";
import type { JobKind, JobState, QueuedJob_Serialize } from "../../src/lib/ipc/bindings";

const job = (jobId: string, kind: JobKind, state: JobState, extra: Partial<QueuedJob_Serialize> = {}): QueuedJob_Serialize => ({
  jobId, kind, state, position: null, done: 0, total: 200, etaS: null, errors: [], ...extra,
});

let jobs: QueuedJob_Serialize[];
let calls: [cmd: string, args: Record<string, unknown>][];
const sent = (cmd: string) => calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const flush = async () => {
  await new Promise((resolve) => setTimeout(resolve));
  await tick();
};
const send = async (event: string, payload: object) => {
  await emit(event, payload);
  await flush();
};
const row = (id: string) => document.querySelector<HTMLElement>(`[data-job="${id}"]`)!;
const order = () => [...document.querySelectorAll<HTMLElement>("[data-job]")].map((r) => r.dataset.job);

function reorder(jobId: string, position: number) {
  const queued = jobs.filter((j) => j.state === "queued" && j.jobId !== jobId);
  queued.splice(position, 0, jobs.find((j) => j.jobId === jobId)!);
  const next = queued.map((j, i) => ({ ...j, position: i }));
  let at = 0;
  jobs = jobs.map((j) => (j.state === "queued" ? next[at++] : j));
  return { jobs, maxConcurrentExports: 1 };
}

beforeEach(() => {
  calls = [];
  jobs = [
    job("run", "export.batch", "running", { done: 57, etaS: 125 }),
    job("q1", "export.batch", "queued", { position: 0 }),
    job("q2", "export.batch", "queued", { position: 1 }),
  ];
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
  mockIPC(
    (cmd, args) => {
      calls.push([cmd, args as Record<string, unknown>]);
      if (cmd === "exp_queue_list") return { jobs, maxConcurrentExports: 1 };
      if (cmd === "exp_queue_reorder") {
        const { jobId, position } = args as { jobId: string; position: number };
        return reorder(jobId, position);
      }
      if (cmd === "exp_queue_retry_failed") return { jobId: "retry" };
      if (cmd === "app_get_info") return { gpu: null };
      if (cmd === "app_get_memory") return { workingSetMb: 1, webviewMb: 0 };
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(async () => {
  cleanup();
  await flush();
  clearMocks();
  vi.restoreAllMocks();
  vi.useRealTimers();
  await setLocale("vi");
});

// TC-E2E-BAT-005
it("lists jobs, reorders queued exports by keyboard and drag, and the status bar counts them", async () => {
  jobs.push(job("sync", "batch.sync", "running", { done: 10, total: 20 }));
  const view = render(QueueView);
  render(StatusBar);
  await flush();
  expect(order()).toEqual(["run", "q1", "q2", "sync"]);
  expect(row("run").textContent).toContain("57/200");
  expect(row("run").textContent).toContain("2:05");
  expect(row("q2").textContent).toContain(t("common.queue.position", { position: 2 }));

  await fireEvent.keyDown(row("q2"), { key: "ArrowUp", altKey: true });
  await flush();
  expect(sent("exp_queue_reorder")).toEqual([{ jobId: "q2", position: 0 }]);
  expect(order()).toEqual(["run", "q2", "q1", "sync"]);
  expect(document.activeElement).toBe(row("q2"));

  await fireEvent.pointerDown(row("q1"), { button: 0 });
  await fireEvent.pointerUp(row("q2"));
  await flush();
  expect(sent("exp_queue_reorder").at(-1)).toEqual({ jobId: "q1", position: 0 });

  // A sync that finished leaves the three exports.
  jobs = jobs.filter((j) => j.jobId !== "sync");
  await send("job://queue-changed", { jobs, maxConcurrentExports: 1 });
  expect(order()).toHaveLength(3);
  expect(document.querySelector('[data-status="jobs"]')!.textContent).toContain("3 · 57/600");
  expect(view.getByRole("list")).toBeTruthy();
});

// TC-E2E-BAT-005: progress is read out at most once per 5 s (REQ-U08-26).
it("announces progress at most once every 5 seconds", async () => {
  let now = 100_000;
  vi.spyOn(Date, "now").mockImplementation(() => now);
  const view = render(QueueView);
  await flush();
  const live = view.container.querySelector("[aria-live]")!;
  const progress = (done: number) =>
    send("job://progress", { jobId: "run", kind: "export.batch", done, total: 200, etaS: 100, current: null });
  await progress(60);
  expect(live.textContent).toContain("60/200");
  expect(row("run").textContent).toContain("60/200");
  now += 4999;
  await progress(61);
  expect(live.textContent).toContain("60/200");
  expect(row("run").textContent).toContain("61/200");
  now += 1;
  await progress(62);
  expect(live.textContent).toContain("62/200");
});

// TC-E2E-BAT-005
it("pauses, confirms Esc before cancelling, shows image errors and retries them", async () => {
  jobs.push(job("old", "export.batch", "done", { done: 200, errors: [["i1", "E_EXPORT_DISK"]] }));
  const view = render(QueueView, { nameOf: (id: string) => (id === "i1" ? "IMG_1.ARW" : undefined) });
  render(DialogHost);
  await flush();

  await fireEvent.click(within(row("run")).getByRole("button", { name: t("batch.queue.pause.label") }));
  expect(sent("exp_pause")).toEqual([{ jobId: "run" }]);

  await fireEvent.keyDown(row("run"), { key: "Escape" });
  await fireEvent.click(view.getByRole("button", { name: t("common.queue.keep") }));
  await flush();
  expect(sent("job_cancel")).toEqual([]);
  await fireEvent.keyDown(row("run"), { key: "Escape" });
  await waitFor(() => expect(document.querySelector("[role=alertdialog]")).toBeTruthy());
  const confirm = document.querySelector<HTMLElement>("[role=alertdialog]")!;
  await fireEvent.click(within(confirm).getByRole("button", { name: t("batch.queue.cancel.label") }));
  await flush();
  expect(sent("job_cancel")).toEqual([{ jobId: "run" }]);

  expect(row("old").textContent).toContain("IMG_1.ARW");
  expect(row("old").textContent).toContain(t("common.error.export_disk"));
  await fireEvent.click(within(row("old")).getByRole("button", { name: t("batch.queue.retry_failed.label") }));
  expect(sent("exp_queue_retry_failed")).toEqual([{ jobId: "old" }]);

  jobs = [job("run", "export.batch", "cancelled", { done: 119 })];
  await send("job://queue-changed", { jobs: [], maxConcurrentExports: 1 });
  expect(row("run").textContent).toContain(t("common.queue.exported", { done: 119, total: 200 }));
});

// TC-E2E-BAT-006
it.each(["vi", "en"] as const)("asks about unfinished jobs and never resumes them by itself (%s)", async (locale) => {
  await setLocale(locale);
  jobs = [job("a", "export.batch", "paused", { done: 57 }), job("b", "export.batch", "paused")];
  const onview = vi.fn();
  const view = render(ResumePrompt, { onview });
  await flush();
  const dialog = view.getByRole("alertdialog");
  expect(dialog.textContent).toContain(t("common.queue.resume_prompt.title", { count: 2 }));
  expect(sent("exp_resume")).toEqual([]);
  expect((await axe.run(dialog, { rules: { "color-contrast": { enabled: false } } })).violations).toEqual([]);
  await fireEvent.click(within(dialog).getByRole("button", { name: t("batch.queue.resume.label") }));
  await flush();
  expect(sent("exp_resume")).toEqual([{ jobId: "a" }, { jobId: "b" }]);
  expect(view.queryByRole("alertdialog")).toBeNull();
});

// TC-E2E-BAT-006
it("opens the queue on View and drops the jobs on Discard", async () => {
  jobs = [job("a", "export.batch", "paused")];
  const onview = vi.fn();
  const view = render(ResumePrompt, { onview });
  await flush();
  await fireEvent.click(view.getByRole("button", { name: t("batch.queue.view.label") }));
  expect(onview).toHaveBeenCalledOnce();
  expect(view.queryByRole("alertdialog")).toBeNull();
  cleanup();
  const again = render(ResumePrompt, { onview });
  await flush();
  await fireEvent.click(again.getByRole("button", { name: t("batch.queue.discard.label") }));
  await flush();
  expect(sent("exp_queue_discard")).toEqual([{ jobId: "a" }]);
  expect(sent("exp_resume")).toEqual([]);
});

it("has no serious axe violations in the queue", async () => {
  jobs.push(job("old", "export.batch", "done", { errors: [["i1", "E_EXPORT_DISK"]] }));
  const view = render(QueueView);
  await flush();
  const result = await axe.run(view.container, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(result.violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
});
