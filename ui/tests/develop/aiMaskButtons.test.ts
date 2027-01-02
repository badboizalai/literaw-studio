import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SvelteMap } from "svelte/reactivity";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import AiMaskButtons from "../../src/lib/develop/mask/AiMaskButtons.svelte";
import MaskPanel from "../../src/lib/develop/mask/MaskPanel.svelte";
import { setLocale, t, tTool } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import { commands, events } from "../../src/lib/ipc/bindings";

const loadLocale = (lang: "vi" | "en") =>
  JSON.parse(readFileSync(resolve(process.cwd(), `../locales/${lang}.json`), "utf8"));

type Listener<T> = (event: { event: string; id: number; payload: T }) => void;

function mockJobEvents() {
  let done: Listener<{ jobId: string; summary: unknown }> | undefined;
  let failed: Listener<{ jobId: string; error: { code: string; messageKey: string; severity: "error"; recoverable: boolean; params?: Record<string, unknown> } }> | undefined;
  let cancelled: Listener<{ jobId: string }> | undefined;

  vi.spyOn(events.jobDone, "listen").mockImplementation(async (cb) => {
    done = cb as unknown as typeof done;
    return () => { done = undefined; };
  });
  vi.spyOn(events.jobFailed, "listen").mockImplementation(async (cb) => {
    failed = cb as unknown as typeof failed;
    return () => { failed = undefined; };
  });
  vi.spyOn(events.jobCancelled, "listen").mockImplementation(async (cb) => {
    cancelled = cb as unknown as typeof cancelled;
    return () => { cancelled = undefined; };
  });

  return {
    emitDone: (jobId: string, summary: unknown) => done?.({ event: "job://done", id: 1, payload: { jobId, summary } }),
    emitFailed: (jobId: string, error: { code: string; messageKey: string; severity: "error"; recoverable: boolean; params?: Record<string, unknown> }) =>
      failed?.({ event: "job://failed", id: 2, payload: { jobId, error } }),
    emitCancelled: (jobId: string) => cancelled?.({ event: "job://cancelled", id: 3, payload: { jobId } }),
  };
}

beforeEach(() => {
  setLocale("vi");
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("AiMaskButtons (SPEC-M05)", () => {
  // TC-E2E-SEG-001 — 4-field ToolKeys and tooltip_short <= 80 in vi and en.
  it("exposes all four mask buttons with 4-field tooltips <= 80 chars in vi and en", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "reduced", missing: ["hair", "clothes", "others"] },
    });
    mockJobEvents();
    const keys: ToolKey[] = [
      "edit.mask.subject",
      "edit.mask.sky",
      "edit.mask.background",
      "edit.mask.person_all",
    ];
    for (const lang of ["vi", "en"] as const) {
      const json = loadLocale(lang);
      for (const key of keys) {
        const leaf = key.split(".").reduce<Record<string, unknown>>((acc, part) => acc[part] as Record<string, unknown>, json);
        expect(typeof leaf.label).toBe("string");
        expect(typeof leaf.tooltip_short).toBe("string");
        expect(typeof leaf.tooltip_long).toBe("string");
        expect(typeof leaf.guide_anchor).toBe("string");
        expect((leaf.tooltip_short as string).length).toBeLessThanOrEqual(80);
      }
    }

    const { container } = render(AiMaskButtons, { sessionId: "s1" });
    for (const key of keys) {
      const button = container.querySelector<HTMLButtonElement>(`button[data-help-key="${key}"]`);
      expect(button).toBeTruthy();
      expect(button?.textContent?.trim()).toBe(tTool(key, "label"));
    }

    setLocale("en");
    await waitFor(() => {
      for (const key of keys) {
        const button = container.querySelector<HTMLButtonElement>(`button[data-help-key="${key}"]`);
        expect(button?.textContent?.trim()).toBe(tTool(key, "label"));
      }
    });
  });

  // TC-E2E-SEG-001 — locks only Segmenter-dependent actions when unavailable; sky stays usable.
  it("locks only person_all when Segmenter is unavailable and announces unavailable via aria-live", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "basic", missing: ["person", "hair"], reason: "license_gate" },
    });
    const generate = vi.spyOn(commands, "maskAiGenerate").mockResolvedValue({
      status: "ok",
      data: {
        maskId: "m-sky",
        paramsVersion: 2,
        classes: ["sky"],
        missing: [],
        capability: "basic",
        lowConfidence: false,
        suggestion: false,
      },
    });
    mockJobEvents();

    const { container } = render(AiMaskButtons, { sessionId: "s1" });
    const personBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.person_all"]')!;
    const skyBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.sky"]')!;
    const subjectBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.subject"]')!;
    const bgBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.background"]')!;

    await waitFor(() => expect(personBtn.getAttribute("aria-disabled")).toBe("true"));
    expect(skyBtn.getAttribute("aria-disabled")).not.toBe("true");
    expect(subjectBtn.getAttribute("aria-disabled")).not.toBe("true");
    expect(bgBtn.getAttribute("aria-disabled")).not.toBe("true");

    // Keyboard-focusable even when locked, and clicking announces unavailable without calling IPC.
    personBtn.focus();
    expect(document.activeElement).toBe(personBtn);
    await fireEvent.click(personBtn);
    expect(generate).not.toHaveBeenCalled();
    const status = container.querySelector('[role="status"][aria-live="polite"]')!;
    expect(status.textContent).toContain(t("common.mask.ai_unavailable"));

    // Sky still invokes classic_sky normally.
    await fireEvent.click(skyBtn);
    expect(generate).toHaveBeenCalledWith("s1", "sky", null);
  });

  // TC-E2E-SEG-001 — async job pending state, cancellation, and suggestion label on completion.
  it("tracks pending job in aria-live and shows suggestion label on completion", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "reduced", missing: ["hair", "clothes", "others"] },
    });
    const generate = vi.spyOn(commands, "maskAiGenerate").mockResolvedValue({
      status: "ok",
      data: { jobId: "job-42" },
    });
    const bus = mockJobEvents();
    const oncreated = vi.fn();

    const { container } = render(AiMaskButtons, { sessionId: "s1", oncreated });
    const subjectBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.subject"]')!;
    await fireEvent.click(subjectBtn);

    expect(generate).toHaveBeenCalledWith("s1", "subject", null);
    const status = container.querySelector('[role="status"][aria-live="polite"]')!;
    await waitFor(() => expect(status.textContent).toContain(t("common.mask.ai_pending")));

    // Ignore unrelated job.
    bus.emitDone("other-job", { kind: "ai.mask", sessionId: "s1", maskId: "m-other", suggestion: false, lowConfidence: false });
    expect(status.textContent).toContain(t("common.mask.ai_pending"));

    // Complete our job as a classic suggestion.
    bus.emitDone("job-42", {
      kind: "ai.mask",
      sessionId: "s1",
      maskId: "m-sub",
      paramsVersion: 3,
      task: "subject",
      classes: ["subject"],
      missing: [],
      capability: "basic",
      lowConfidence: false,
      suggestion: true,
      regenerated: false,
    });

    await waitFor(() => expect(status.textContent).toContain(t("common.mask.ai_suggestion")));
    expect(oncreated).toHaveBeenCalledWith({
      maskId: "m-sub",
      task: "subject",
      suggestion: true,
      lowConfidence: false,
    });
  });

  // TC-E2E-SEG-001 — person_all passes options { classes: ["person"] }.
  it("invokes person task with classes:['person'] when Segmenter is available", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "reduced", missing: ["hair", "clothes", "others"] },
    });
    const generate = vi.spyOn(commands, "maskAiGenerate").mockResolvedValue({
      status: "ok",
      data: {
        maskId: "m-all",
        paramsVersion: 2,
        classes: ["person"],
        missing: [],
        capability: "reduced",
        lowConfidence: false,
        suggestion: false,
      },
    });
    mockJobEvents();

    const { container } = render(AiMaskButtons, { sessionId: "s1" });
    const personBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="edit.mask.person_all"]')!;
    await fireEvent.click(personBtn);
    expect(generate).toHaveBeenCalledWith("s1", "person", { classes: ["person"] });
  });

  // TC-E2E-SEG-001 — no sky / no face shows polite guidance, not an error alert.
  it("shows guidance without error alert when no sky or no subject is detected", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "reduced", missing: ["hair", "clothes", "others"] },
    });
    const generate = vi.spyOn(commands, "maskAiGenerate")
      .mockResolvedValueOnce({
        status: "ok",
        data: {
          maskId: "m-sky-empty",
          paramsVersion: 2,
          classes: ["sky"],
          missing: [],
          capability: "basic",
          lowConfidence: true,
          suggestion: true,
        },
      })
      .mockResolvedValueOnce({
        status: "error",
        error: {
          code: "E_AI_FAILED",
          messageKey: "common.error.ai_failed",
          severity: "error",
          recoverable: true,
          params: { reason: "empty_subject" },
        },
      });
    mockJobEvents();

    const { container } = render(AiMaskButtons, { sessionId: "s1" });
    const status = container.querySelector('[role="status"][aria-live="polite"]')!;

    await fireEvent.click(container.querySelector('button[data-help-key="edit.mask.sky"]')!);
    await waitFor(() => expect(status.textContent).toContain(t("common.mask.sky_none")));
    expect(container.querySelector('[role="alert"]')).toBeNull();

    await fireEvent.click(container.querySelector('button[data-help-key="edit.mask.background"]')!);
    await waitFor(() => expect(status.textContent).toContain(t("common.mask.subject_none")));
    expect(container.querySelector('[role="alert"]')).toBeNull();
    expect(generate).toHaveBeenCalledTimes(2);
  });

  // TC-E2E-SEG-001 — background regeneration announces once in aria-live.
  it("announces regenerated mask notification once when background job completes", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "reduced", missing: ["hair", "clothes", "others"] },
    });
    const bus = mockJobEvents();

    const { container } = render(AiMaskButtons, { sessionId: "s1" });
    await waitFor(() => expect(events.jobDone.listen).toHaveBeenCalled());
    bus.emitDone("regen-1", {
      kind: "ai.mask",
      sessionId: "s1",
      maskId: "m-sky",
      paramsVersion: 4,
      task: "sky",
      classes: ["sky"],
      missing: [],
      capability: "basic",
      lowConfidence: false,
      suggestion: false,
      regenerated: true,
    });

    const status = container.querySelector('[role="status"][aria-live="polite"]')!;
    await waitFor(() => expect(status.textContent).toContain(t("common.mask.ai_regenerated")));
  });

  // TC-E2E-SEG-001 — MaskPanel mounts AiMaskButtons and marks suggestion masks.
  it("mounts AiMaskButtons inside MaskPanel and marks suggestion masks", async () => {
    vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({
      status: "ok",
      data: { capability: "basic", missing: ["person"] },
    });
    const params = new SvelteMap<string, unknown>();
    vi.spyOn(commands, "maskAiGenerate").mockImplementation(async () => {
      params.set("/masks", [{ id: "m-sub", type: "ai", name_key: "edit.mask.subject.label" }]);
      return {
        status: "ok",
        data: {
          maskId: "m-sub",
          paramsVersion: 2,
          classes: ["subject"],
          missing: [],
          capability: "basic",
          lowConfidence: false,
          suggestion: true,
        },
      };
    });
    mockJobEvents();

    const { container } = render(MaskPanel, { sessionId: "s1", store: params });
    await fireEvent.click(container.querySelector('button[data-help-key="edit.mask.subject"]')!);
    await waitFor(() => expect(container.textContent).toContain(t("common.mask.ai_suggestion")));
  });
});
