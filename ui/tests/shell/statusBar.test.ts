// TC-UNIT-SHELL-011: status bar Intl vi/en, 1 Hz visible-only polling, job progress, banner dedupe (AC-U01-15).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import DegradedBanner, { degraded } from "../../src/lib/shell/DegradedBanner.svelte";
import StatusBar from "../../src/lib/shell/StatusBar.svelte";
import { setLocale } from "../../src/lib/i18n";
import viJson from "../../../locales/vi.json";

let gpu: { name: string } | null;
let polls: number;
let visibility: DocumentVisibilityState;

const item = (id: string) => document.querySelector(`[data-status="${id}"]`)!.textContent;
const banner = () => document.querySelector<HTMLElement>("[data-degraded]");
const flush = async () => {
  await vi.advanceTimersByTimeAsync(0);
  await tick();
};
const send = async (event: string, payload: object) => {
  await emit(event, payload);
  await flush();
};
const degrade = (reason: string) => send("dev://degraded", { sessionId: "s1", reason });

beforeEach(() => {
  vi.useFakeTimers();
  gpu = { name: "Intel Iris Xe" };
  polls = 0;
  visibility = "visible";
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() => visibility);
  mockIPC(
    (cmd) => {
      if (cmd === "app_get_info") return { gpu };
      if (cmd === "app_get_memory") return (polls++, { workingSetMb: 1000, webviewMb: 234 });
    },
    { shouldMockEvents: true },
  );
});
afterEach(async () => {
  cleanup();
  await flush(); // unlisten runs async and needs the mocks still installed
  degraded.reset();
  clearMocks();
  vi.restoreAllMocks();
  vi.useRealTimers();
  await setLocale("vi");
});

describe("TC-UNIT-SHELL-011 status bar", () => {
  it("shows GPU, zoom and memory formatted for vi and en", async () => {
    render(StatusBar, { zoom: 0.5 });
    await flush();
    expect(item("gpu")).toContain("Intel Iris Xe");
    expect(item("zoom")).toContain("50%");
    expect(item("memory")).toContain("1.234 MB");
    await setLocale("en");
    await tick();
    expect(item("memory")).toContain("1,234 MB");
  });

  it("shows CPU without a GPU, 'suy giảm' after a GPU fallback, and no zoom without an image", async () => {
    gpu = null;
    render(StatusBar);
    await flush();
    expect(item("gpu")).toContain("CPU");
    expect(document.querySelector('[data-status="zoom"]')).toBeNull();
    await degrade("cpu_fallback");
    expect(item("gpu")).toContain(viJson.common.status.gpu_degraded);
  });

  it("polls memory at most once per second and not while hidden", async () => {
    render(StatusBar);
    await flush();
    expect(polls).toBe(1);
    await vi.advanceTimersByTimeAsync(3000);
    expect(polls).toBe(4);
    visibility = "hidden";
    await vi.advanceTimersByTimeAsync(3000);
    expect(polls).toBe(4);
    cleanup();
    visibility = "visible";
    await vi.advanceTimersByTimeAsync(3000);
    expect(polls).toBe(4);
  });

  it("counts running jobs and shows their total progress until each one ends", async () => {
    render(StatusBar);
    await flush();
    const progress = (jobId: string, done: number) =>
      send("job://progress", { jobId, kind: "export.batch", done, total: 10, etaS: null });
    await progress("a", 3);
    expect(item("jobs")).toContain("3/10");
    await progress("b", 5);
    expect(item("jobs")).toContain("2 · 8/20");
    await send("job://done", { jobId: "b" });
    expect(item("jobs")).toContain("1 · 3/10");
    await send("job://cancelled", { jobId: "a" });
    expect(item("jobs")).not.toContain("/");
    await progress("c", 1);
    await send("job://failed", { jobId: "c" });
    expect(item("jobs")).not.toContain("/");
  });
});

describe("TC-UNIT-SHELL-011 degraded banner", () => {
  const buttons = () => [...banner()!.querySelectorAll("button")];
  const close = () => fireEvent.click(buttons()[1]);

  it("shows each reason once per session and can be closed", async () => {
    render(DegradedBanner);
    await flush();
    expect(banner()).toBeNull();
    await degrade("cpu_fallback");
    await degrade("cpu_fallback");
    expect(banner()!.textContent).toContain(viJson.common.shell.degraded.cpu_fallback);
    await close();
    expect(banner()).toBeNull();
    await degrade("cpu_fallback");
    expect(banner()).toBeNull();
    await degrade("low_memory");
    expect(banner()!.textContent).toContain(viJson.common.shell.degraded.low_memory);
  });

  it("warns when app_get_info reports no GPU and opens the guide", async () => {
    gpu = null;
    const open = vi.fn();
    window.addEventListener("help:open-guide", open);
    render(DegradedBanner);
    await flush();
    expect(banner()!.textContent).toContain(viJson.common.shell.degraded.no_gpu);
    await fireEvent.click(buttons()[0]);
    expect((open.mock.calls[0][0] as CustomEvent).detail.anchor).toBe("12-cau-hoi-thuong-gap#faq-loi");
    window.removeEventListener("help:open-guide", open);
  });

  it("has a message for every DegradeReason", async () => {
    render(DegradedBanner);
    await flush();
    for (const reason of ["gpu_lost", "cpu_fallback", "low_memory", "gpu_switch", "lut_missing", "ai_unavailable"] as const) {
      await degrade(reason);
      expect(banner()!.textContent).toContain(viJson.common.shell.degraded[reason]);
      await close();
    }
  });
});
