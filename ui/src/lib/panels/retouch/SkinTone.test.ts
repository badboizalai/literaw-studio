import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import en from "../../../../../locales/en.json";
import viMessages from "../../../../../locales/vi.json";
import { DevelopParamStore } from "../../develop/params/paramStore.svelte";
import { initI18n } from "../../i18n";
import { commands, type FaceSummaryDto } from "../../ipc/bindings";
import SkinPanel from "./SkinPanel.svelte";

vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

const face: FaceSummaryDto = {
  faceId: "f000000000000001", bbox: { x: 0.1, y: 0.2, w: 0.3, h: 0.4 },
  quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
  landmarksCount: 0, confidence: 0.98, sizeClass: "large",
};
const saved = {
  id: "tone", type: "skin_tone", face_ref: { faceId: face.faceId },
  params: { preset: "warm_white", amount: 40, apply_to: "all_skin" }, opacity: 78,
};
const auto = {
  id: "even", type: "skin_even", face_ref: { faceId: face.faceId }, auto: true,
  params: { amount: 30, keep_flush: 40, body_match: 0 },
};
const ok = <T,>(data: T) => ({ status: "ok" as const, data });

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  initI18n("vi");
});

async function open(layers: unknown[], locale: "vi" | "en" = "en") {
  initI18n(locale);
  const store = new DevelopParamStore("s1", []);
  const snapshot = (nextLayers: unknown[]) => ok({ params: { retouch: { layers: nextLayers } }, paramsVersion: 1, sourceKind: "raw" as const });
  const load = vi.spyOn(commands, "devGetParams").mockResolvedValue(snapshot(layers));
  vi.spyOn(commands, "retAnalyzeFaces").mockResolvedValue(ok({ faces: [face], rejectedCount: 0, fromCache: true, ms: null }));
  await store.load();
  const { container } = render(SkinPanel, { props: { store } });
  const analyze = container.querySelector<HTMLButtonElement>('button[data-help-key="retouch.face.analyze"]');
  expect(analyze).toBeTruthy();
  await fireEvent.click(analyze!);
  await waitFor(() => expect(container.querySelector('button[data-help-key="retouch.face.face_picker"]')).toBeTruthy());
  await fireEvent.click(container.querySelector('button[data-help-key="retouch.face.face_picker"]')!);
  return { store, load, snapshot, container };
}

function mockUpsert() {
  return vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: saved.id, paramsVersion: 2, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [],
    toneNotices: [{ faceId: face.faceId, reason: "body_mask_unavailable" }],
  }));
}

// TC-E2E-SKIN-071
it("offers only Keep on a fresh face, with labelled 0–100 controls", async () => {
  await open([]);
  const group = within(screen.getByRole("radiogroup", { name: "Skin tone" }));
  expect(group.getAllByRole("radio")).toHaveLength(1);
  expect(group.getByRole<HTMLInputElement>("radio", { name: "Keep original tone" }).checked).toBe(true);
  for (const name of ["Even skin tone amount", "Keep cheek flush", "Match face and body", "Redness reduction amount", "Keep cheek flush (redness)", "Skin tone amount"]) {
    const slider = screen.getByRole<HTMLInputElement>("slider", { name });
    expect([slider.min, slider.max, slider.step]).toEqual(["0", "100", "1"]);
  }
  const applyTo = screen.getByRole<HTMLSelectElement>("combobox", { name: "Apply skin tone to" });
  expect([...applyTo.options].map((o) => o.value)).toEqual(["all_skin", "face_only"]);
});

// TC-E2E-SKIN-071
it("preserves a saved preset during keyboard amount edits and follows the undo snapshot", async () => {
  const upsert = mockUpsert();
  const { store, load, snapshot } = await open([saved]);
  const group = within(screen.getByRole("radiogroup", { name: "Skin tone" }));
  expect(group.getAllByRole("radio")).toHaveLength(1);
  expect(group.getByRole<HTMLInputElement>("radio", { name: "Keep original tone" }).checked).toBe(false);
  expect(screen.getByText("Bright warm skin")).toBeTruthy();
  expect(upsert).not.toHaveBeenCalled();
  load.mockResolvedValue(snapshot([{ ...saved, params: { ...saved.params, amount: 50 } }]));
  const amount = screen.getByRole<HTMLInputElement>("slider", { name: "Skin tone amount" });
  await fireEvent.keyDown(amount, { key: "ArrowRight", shiftKey: true });
  await waitFor(() => expect(upsert).toHaveBeenCalledExactlyOnceWith("s1", expect.objectContaining({
    id: "tone", type: "skin_tone", opacity: 78, faceRef: { faceId: face.faceId, bboxNorm: [0.1, 0.2, 0.3, 0.4] },
    params: { preset: "warm_white", amount: 50, apply_to: "all_skin" },
  })));
  await waitFor(() => expect(amount.value).toBe("50"));
  expect(screen.getByText("Body or neck mask unavailable. Using face only.")).toBeTruthy();
  load.mockResolvedValue(snapshot([saved]));
  await store.load();
  await waitFor(() => expect(amount.value).toBe("40"));
});

// TC-E2E-SKIN-071
it("turns off the generated skin color layers for the selected face while keeping manual edits", async () => {
  const remove = vi.spyOn(commands, "retLayerDelete").mockResolvedValue(ok({ paramsVersion: 2 }));
  await open([saved, auto, { ...saved, id: "other-tone", auto: true, face_ref: { faceId: "f000000000000002" } }]);
  await fireEvent.click(document.querySelector('button[data-help-key="retouch.skin.smooth_off"]')!);
  await waitFor(() => expect(remove).toHaveBeenCalledExactlyOnceWith("s1", ["even"]));
});

// TC-E2E-SKIN-071
it.each([["vi", viMessages], ["en", en]] as const)(
  "provides neutral labels, four-field tooltips, original CN/EN names and valid anchors in %s",
  async (locale, messages) => {
    await open([], locale);
    const skin = messages.retouch.skin as Record<string, { label: string; tooltip_short: string; tooltip_long: string; guide_anchor: string }>;
    const keys = [
      "even_tone", "even_amount", "even_keep_flush", "even_body_match",
      "redness", "redness_amount", "redness_keep_flush",
      "tone_preset", "tone_keep", "cool_white", "warm_white", "tone_cream", "tone_honey", "tone_amount", "tone_apply_to",
    ] as const;
    const forbidden = /chuẩn|đẹp hơn|da xấu|douyin/i;
    for (const key of keys) {
      const leaf = skin[key];
      expect(Object.keys(leaf).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
      expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
      expect(leaf.guide_anchor).toMatch(/^06-retouch-da#(deu-mau-da|khu-do|tong-da)$/);
      expect(`${leaf.label} ${leaf.tooltip_short} ${leaf.tooltip_long}`).not.toMatch(forbidden);
    }
    expect(skin.cool_white.label).toBe(locale === "vi" ? "Da sáng lạnh" : "Bright cool skin");
    expect(skin.warm_white.label).toBe(locale === "vi" ? "Da sáng ấm" : "Bright warm skin");
    expect(skin.cool_white.tooltip_long).toContain("冷白皮");
    expect(skin.warm_white.tooltip_long).toContain("暖白皮");
    expect(skin.tone_cream.tooltip_long).toContain("奶油肌");
    expect(skin.tone_honey.tooltip_long).toContain("蜜糖肌");
  },
);
