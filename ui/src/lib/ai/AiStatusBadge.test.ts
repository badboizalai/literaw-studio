// TC-UNIT-AIRT-008: status badge and the once-per-session CPU fallback toast (REQ-M02-13).
import { cleanup, render } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import viJson from "../../../../locales/vi.json";
import ToastHost, { toasts } from "../shell/hosts/ToastHost.svelte";
import AiStatusBadge from "./AiStatusBadge.svelte";

const flush = async () => {
  await new Promise((r) => setTimeout(r));
  await tick();
};
const send = async (event: string, payload: object) => {
  await emit(event, payload);
  await flush();
};
const badge = () => document.querySelector('[data-status="ai"]')?.textContent;
const shown = () => [...document.querySelectorAll("[data-toast]")];
const status = viJson.common.status.ai;

beforeEach(async () => {
  mockIPC((cmd) => (cmd === "ai_get_runtime" ? { provider: null, degraded: false } : null), {
    shouldMockEvents: true,
  });
  render(ToastHost);
  render(AiStatusBadge);
  await flush();
});
afterEach(async () => {
  toasts.clear();
  cleanup();
  await flush();
  clearMocks();
});

describe("TC-UNIT-AIRT-008 AI status badge", () => {
  it("is hidden until AI runs, then follows provider, download and revocation", async () => {
    expect(badge()).toBeUndefined();
    await send("ai://runtime-changed", { provider: "directml", reason: "init" });
    expect(badge()).toBe(status.gpu);
    await send("job://progress", { jobId: "j_1", kind: "download", done: 1, total: 4, current: "m" });
    expect(badge()).toBe(status.downloading.replace("{percent}", "25"));
    await send("job://done", { jobId: "j_1", summary: null });
    expect(badge()).toBe(status.gpu);
    await send("ai://model-state", { modelId: "m", state: "revoked" });
    expect(badge()).toBe(status.revoked);
  });

  it("toasts the CPU fallback once per session", async () => {
    await send("ai://runtime-changed", { provider: "cpu", reason: "cpu_fallback", modelId: "a" });
    await send("ai://runtime-changed", { provider: "cpu", reason: "device_lost", modelId: "b" });
    expect(badge()).toBe(status.cpu_fallback);
    expect(shown()).toHaveLength(1);
    expect(shown()[0].textContent).toContain(viJson.common.toast.ai_cpu_fallback);
  });
});
