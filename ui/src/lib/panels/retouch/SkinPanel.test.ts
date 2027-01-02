import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { DevelopParamStore } from "../../develop/params/paramStore.svelte";
import { initI18n } from "../../i18n";
import { commands } from "../../ipc/bindings";
import SkinPanel, { encodeStroke } from "./SkinPanel.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  initI18n("vi");
});

const saved = {
  id: "layer-1", type: "skin_smooth", auto: true,
  face_ref: { faceId: "f1", bboxNorm: [0.1, 0.1, 0.5, 0.5] },
  ai: { task: "face_parts", classes: ["face_skin"] },
  params: { mode: "ai", amount: 50, texture: 55 },
};
const ok = <T,>(data: T) => ({ status: "ok" as const, data });

async function setup() {
  const store = new DevelopParamStore("s1", []);
  vi.spyOn(commands, "devGetParams").mockResolvedValue(ok({
    params: { retouch: { layers: [saved, { id: "hand", type: "dnb_manual" },
      { id: "auto-eye", type: "eye_enhance", auto: true, params: { brighten: 10, vessel: 25, detail: 0 } },
      { id: "auto-teeth", type: "teeth_whiten", auto: true, params: { amount: 15 } },
      { id: "manual-eye", type: "eye_enhance", auto: false, params: { brighten: 20, vessel: 0, detail: 0 } },
    ] } },
    paramsVersion: 1, sourceKind: "raw",
  }));
  await store.load();
  return render(SkinPanel, { props: { store } });
}

// TC-E2E-SKIN-002
it.each(["vi", "en"] as const)("labels and documents every skin control in %s", async (locale) => {
  initI18n(locale);
  const { container } = await setup();
  const { default: messages } = locale === "vi" ? await import("../../../../../locales/vi.json") : await import("../../../../../locales/en.json");
  const skin = messages.retouch.skin;
  const region = screen.getByRole("region", { name: skin.panel.label });
  for (const control of region.querySelectorAll<HTMLElement>('[data-help-key^="retouch.skin."]')) {
    expect(control.getAttribute("aria-label")).toBeTruthy();
    const key = control.dataset.helpKey!.split(".").at(-1)! as keyof typeof skin;
    const leaf = skin[key];
    expect(leaf).toEqual({
      label: expect.any(String), tooltip_short: expect.any(String),
      tooltip_long: expect.any(String), guide_anchor: expect.any(String),
    });
    if (typeof leaf === "object") expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
  }
  const mode = within(region).getByRole<HTMLSelectElement>("combobox", { name: skin.smooth_mode.label });
  expect(mode.value).toBe("freqsep");
  expect([...mode.options].map((option) => option.value)).toEqual(["highpass", "freqsep", "neutral_gray"]);
  expect(within(region).getByText(messages.common.skin.info_ai_unavailable)).toBeTruthy();
  expect(container.querySelector('input[data-help-key="retouch.skin.smooth_amount"]')).toBeTruthy();
});

it("preserves a saved AI mode while editing its values and removes only automatic layers at level zero", async () => {
  const upsert = vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: saved.id, paramsVersion: 2, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [], toneNotices: [],
  }));
  const remove = vi.spyOn(commands, "retLayerDelete").mockResolvedValue(ok({ paramsVersion: 3 }));
  const { container } = await setup();
  const amount = container.querySelector<HTMLInputElement>('input[data-help-key="retouch.skin.smooth_amount"]')!;
  await fireEvent.input(amount, { target: { value: "52" } });
  await fireEvent.change(amount);
  await waitFor(() => expect(upsert).toHaveBeenCalledWith("s1", expect.objectContaining({
    id: saved.id, faceRef: saved.face_ref, ai: saved.ai, params: expect.objectContaining({ mode: "ai", amount: 52 }),
  })));
  await fireEvent.click(container.querySelector('button[data-help-key="retouch.skin.smooth_off"]')!);
  await waitFor(() => expect(remove).toHaveBeenCalledWith("s1", [saved.id, "auto-eye", "auto-teeth"]));
});

// TC-E2E-DB-001
it("encodes a stroke in frame O with signed deltas and pressure", () => {
  const points = [
    [32768, 32768, 255], [32801, 32768, 230], [32834, 32781, 204],
  ].map(([x, y, p]) => ({ u: x / 65535, v: y / 65535, pressure: p / 255 }));
  expect(encodeStroke(points, 6000)).toBe("lrs1:AQMAgACA_0IA5kIazA");
  expect(encodeStroke([{ u: 0, v: 1, pressure: 1 }], 6000)).toBe("lrs1:AQEAAP___w");
});

// TC-E2E-DB-002
it("toggles observation on the viewer without writing parameters", async () => {
  const overlay = vi.spyOn(commands, "retSetOverlay").mockResolvedValue(ok(null));
  const upsert = vi.spyOn(commands, "retLayerUpsert");
  const { container } = await setup();
  const button = container.querySelector('button[data-help-key="retouch.skin.obs_view"]')!;
  await fireEvent.click(button);
  await waitFor(() => expect(button.getAttribute("aria-pressed")).toBe("true"));
  await fireEvent.click(button);
  await waitFor(() => expect(button.getAttribute("aria-pressed")).toBe("false"));
  expect(overlay.mock.calls).toEqual([["s1", "dnb_observe"], ["s1", "none"]]);
  expect(upsert).not.toHaveBeenCalled();
});
