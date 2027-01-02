import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import en from "../../../../../locales/en.json";
import viMessages from "../../../../../locales/vi.json";
import { DevelopParamStore } from "../../develop/params/paramStore.svelte";
import { initI18n } from "../../i18n";
import { commands, type FaceSummaryDto } from "../../ipc/bindings";
import FeaturesPanel from "./FeaturesPanel.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  initI18n("vi");
});

const face: FaceSummaryDto = {
  faceId: "f000000000000001", bbox: { x: 0.1, y: 0.2, w: 0.3, h: 0.4 },
  quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
  landmarksCount: 0, confidence: 0.98, sizeClass: "large",
};
const saved = {
  id: "lip", type: "lip_color", face_ref: { faceId: face.faceId },
  params: { saturation: -20, hue: 15, gloss: 10 }, opacity: 73, enabled: true,
};
const other = {
  ...saved, id: "other-lip", face_ref: { faceId: "f000000000000002" }, params: { ...saved.params, hue: -60 },
};
const ok = <T,>(data: T) => ({ status: "ok" as const, data });

async function setup(layers: unknown[] = [other, saved]) {
  const store = new DevelopParamStore("s1", []);
  const load = vi.spyOn(commands, "devGetParams").mockResolvedValue(ok({
    params: { retouch: { layers } }, paramsVersion: 1, sourceKind: "raw",
  }));
  await store.load();
  return { ...render(FeaturesPanel, { props: { store, face } }), load };
}

// TC-E2E-FEAT-002
it.each([["vi", viMessages], ["en", en]] as const)("provides named controls and four-field help in %s", async (locale, messages) => {
  initI18n(locale);
  const { container } = await setup();
  const sliders = ["eye_brighten", "eye_redness", "eye_enhance", "teeth_whiten", "lips_saturation", "lips_hue", "lips_gloss"];
  for (const key of sliders) {
    expect(container.querySelector(`input[data-help-key="retouch.face.${key}"]`)).toBeTruthy();
  }
  const leaves = messages.retouch.face as Record<string, { label: string; tooltip_short: string }>;
  for (const control of container.querySelectorAll<HTMLInputElement>("[data-help-key]")) {
    const leaf = leaves[control.dataset.helpKey!.split(".").at(-1)!];
    expect(Object.keys(leaf).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
    expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
    expect(control.getAttribute("aria-label")).toBe(leaf.label);
  }
});

it("edits only the selected face and keeps the other lip parameters and layer opacity", async () => {
  const upsert = vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: saved.id, paramsVersion: 2, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [], toneNotices: [],
  }));
  const { load } = await setup();
  const hue = screen.getByRole<HTMLInputElement>("slider", { name: "Sắc môi" });
  expect(hue.value).toBe("15");
  expect(hue.getAttribute("aria-valuetext")).toBe("15");
  await fireEvent.keyDown(hue, { key: "ArrowLeft", shiftKey: true });
  await waitFor(() => expect(upsert).toHaveBeenCalledWith("s1", {
    type: "lip_color", id: "lip", faceRef: { faceId: face.faceId, bboxNorm: [0.1, 0.2, 0.3, 0.4] },
    params: { saturation: -20, hue: 5, gloss: 10 }, opacity: 73, enabled: true,
  }));
  await waitFor(() => expect(load).toHaveBeenCalledTimes(2));
  await fireEvent.click(within(screen.getByRole("group", { name: "Màu môi" })).getByRole("checkbox", { name: "Bật lớp" }));
  await waitFor(() => expect(upsert).toHaveBeenLastCalledWith("s1", expect.objectContaining({
    id: "lip", enabled: false, opacity: 73,
  })));
});

it("shows a skipped teeth edit as info and restores the slider when no layer was created", async () => {
  const upsert = vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: "", paramsVersion: 1, metrics: [], scaleFallback: false,
    featureNotices: [{ faceId: face.faceId, type: "teeth_whiten", reason: "teeth_not_visible" }], liquifyNotices: [], toneNotices: [],
  }));
  await setup();
  const teeth = screen.getByRole<HTMLInputElement>("slider", { name: viMessages.retouch.face.teeth_whiten.label });
  await fireEvent.change(teeth, { target: { value: "15" } });
  await waitFor(() => expect(within(screen.getByRole("group", { name: "Răng" })).getByRole("status").textContent).toContain("Không thấy đủ răng"));
  await waitFor(() => expect(teeth.value).toBe("0"));
  expect(upsert).toHaveBeenCalledWith("s1", expect.objectContaining({ params: { amount: 15 } }));
});

it("can disable the automatic layer when a manual layer also exists for that feature and face", async () => {
  const auto = { ...saved, id: "auto-eye", type: "eye_enhance", auto: true, params: { brighten: 10, vessel: 25, detail: 0 } };
  const manual = { ...auto, id: "manual-eye", auto: false, params: { ...auto.params, brighten: 18 } };
  const upsert = vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: auto.id, paramsVersion: 2, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [], toneNotices: [],
  }));
  await setup([manual, auto]);
  const eyes = screen.getByRole("group", { name: "Mắt" });
  const autoEditor = within(eyes).getByRole("group", { name: "Lớp tự động 2" });
  await fireEvent.click(within(autoEditor).getByRole("checkbox", { name: "Bật lớp" }));
  await waitFor(() => expect(upsert).toHaveBeenCalledExactlyOnceWith("s1", expect.objectContaining({
    id: auto.id, enabled: false, params: auto.params,
  })));
});
