// TC-UNIT-AIRT-008: AI settings controls and their tooltip keys (REQ-M02-22).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../../locales/en.json";
import viJson from "../../../../locales/vi.json";
import DialogHost from "../shell/hosts/DialogHost.svelte";
import ToastHost, { toasts } from "../shell/hosts/ToastHost.svelte";
import AiSettings from "./AiSettings.svelte";

let calls: string[];
let onchange: ReturnType<typeof vi.fn<(key: string, value: string | boolean) => void>>;

const flush = async () => {
  await new Promise((r) => setTimeout(r));
  await tick();
};
const control = (key: string) =>
  document.querySelector<HTMLElement>(`[data-help-key="common.settings.ai.${key}"]`)!;
const dialogButton = (name: string) =>
  [...document.querySelectorAll('[role="alertdialog"] button')].find((b) => b.textContent === name) as HTMLElement;

beforeEach(async () => {
  calls = [];
  onchange = vi.fn<(key: string, value: string | boolean) => void>();
  mockIPC((cmd) => {
    calls.push(cmd);
    if (cmd === "ai_list_adapters")
      return [{ luidHash: "abc", name: "RTX 4060", vramMb: 8192, integrated: false, blocked: false, blockReason: null }];
    if (cmd === "ai_cache_purge") return { freedBytes: 2048 };
    return null;
  });
  render(ToastHost);
  render(DialogHost);
  render(AiSettings, {
    value: { provider: "auto", adapter: "follow_pipeline", force_fp32: true, air_gapped: false },
    onchange,
  });
  await flush();
});
afterEach(() => {
  toasts.clear();
  cleanup();
  clearMocks();
});

describe("TC-UNIT-AIRT-008 AI settings", () => {
  it("reports provider, adapter, fp32 and air-gapped changes by setting key", async () => {
    await fireEvent.change(control("provider"), { target: { value: "cpu" } });
    await fireEvent.change(control("adapter"), { target: { value: "abc" } });
    await fireEvent.click(control("force_fp32"));
    await fireEvent.click(control("air_gapped"));
    expect(onchange.mock.calls).toEqual([
      ["ai.provider", "cpu"],
      ["ai.adapter", "abc"],
      ["ai.force_fp32", false],
      ["privacy.air_gapped", true],
    ]);
  });

  it("retries the GPU, and deletes face data only after confirmation", async () => {
    await fireEvent.click(control("retry_gpu"));
    await flush();
    expect(calls).toContain("ai_reset_health");

    await fireEvent.click(control("purge_face_data"));
    await flush();
    await fireEvent.click(dialogButton(viJson.common.button.cancel));
    await flush();
    expect(calls).not.toContain("ai_cache_purge");
    await fireEvent.click(control("purge_face_data"));
    await flush();
    await fireEvent.click(dialogButton(viJson.common.button.delete));
    await flush();
    expect(calls).toContain("ai_cache_purge");
  });

  it("gives every control the four tooltip fields in vi and en", () => {
    const keys = [...document.querySelectorAll('[data-help-key^="common.settings.ai."]')].map(
      (e) => e.getAttribute("data-help-key")!.split(".").at(-1)!,
    );
    expect(keys).toEqual(["provider", "adapter", "force_fp32", "air_gapped", "retry_gpu", "purge_face_data"]);
    for (const json of [viJson, en]) {
      const tools = json.common.settings.ai as unknown as Record<string, Record<string, string>>;
      for (const key of keys)
        for (const field of ["label", "tooltip_short", "tooltip_long", "guide_anchor"])
          expect(tools[key][field], `${key}.${field}`).toBeTruthy();
    }
  });
});
