import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import en from "../../../../../locales/en.json";
import viMessages from "../../../../../locales/vi.json";
import { createLiquifyTool } from "../../canvas/tools/LiquifyBrushTool";
import { DevelopParamStore } from "../../develop/params/paramStore.svelte";
import { initI18n } from "../../i18n";
import { commands, type FaceSummaryDto } from "../../ipc/bindings";
import ConfirmFaceChange from "./ConfirmFaceChange.svelte";
import { drawLiquifyOverlay } from "./LandmarkOverlay.svelte";
import LiquifyPanel from "./LiquifyPanel.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  initI18n("vi");
});

const ok = <T,>(data: T) => ({ status: "ok" as const, data });
const face: FaceSummaryDto = {
  faceId: "f000000000000001", bbox: { x: 0.1, y: 0.2, w: 0.3, h: 0.4 },
  quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
  landmarksCount: 478, confidence: 0.98, sizeClass: "large",
};
const identity = [1, 0, 0, 0, 1, 0, 0, 0, 1];

async function setup(params: Record<string, unknown> = {}, props: Record<string, unknown> = {}) {
  const store = new DevelopParamStore("s1", []);
  const layers = [{ id: "liq", type: "liquify_face", face_ref: { faceId: face.faceId }, params }];
  vi.spyOn(commands, "devGetParams").mockResolvedValue(ok({ params: { retouch: { layers } }, paramsVersion: 1, sourceKind: "raw" }));
  const metrics = vi.spyOn(commands, "retGetMetrics").mockResolvedValue(ok({
    liquify: [{ faceId: face.faceId, lambdaEff: 0.5, limited: ["identity"] }], liquifyNotices: [],
  } as never));
  const upsert = vi.spyOn(commands, "retLayerUpsert").mockResolvedValue(ok({
    layerId: "liq", paramsVersion: 2, metrics: [], scaleFallback: false, featureNotices: [], liquifyNotices: [], toneNotices: [],
  }));
  await store.load();
  render(LiquifyPanel, { props: { store, face, imageSize: { width: 400, height: 200 }, ...props } });
  return { store, upsert, metrics };
}

const leaf = (messages: typeof viMessages, key: string) =>
  (messages.retouch.liquify as Record<string, { label: string; tooltip_short: string }>)[key];

// TC-E2E-LIQ-006
it.each([["vi", viMessages], ["en", en]] as const)("shows nine named sliders with four-field help in %s", async (locale, messages) => {
  initI18n(locale);
  await setup({}, { setSkinTool: () => true });
  const params = ["face_width", "jaw_vline", "chin", "nose_width", "nose_length", "eye_size", "eye_distance", "mouth_size", "smile"];
  for (const key of params) {
    const slider = screen.getByRole("slider", { name: leaf(messages, key).label });
    expect(slider.getAttribute("data-help-key")).toBe(`retouch.liquify.${key}`);
    expect(slider.getAttribute("min")).toBe(key === "smile" ? "0" : "-100");
  }
  for (const key of ["push_brush", "pucker_brush", "bloat_brush", "reconstruct_brush", "brush_size", "brush_pressure", "protect_lines", "reset_face"]) {
    expect(Object.keys(leaf(messages, key)).sort()).toEqual(["guide_anchor", "label", "tooltip_long", "tooltip_short"]);
    expect(leaf(messages, key).tooltip_short.length).toBeLessThanOrEqual(80);
  }
  expect(screen.queryByRole("slider", { name: leaf(messages, "forehead").label })).toBeNull();
});

it("shows the limited state as text with the effective value", async () => {
  await setup({ face_width: -40 });
  const slider = screen.getByRole("slider", { name: leaf(viMessages, "face_width").label });
  await waitFor(() => expect(slider.getAttribute("aria-valuetext")).toContain("-20"));
  expect(screen.getByText(viMessages.common.liquify.limited_identity)).toBeTruthy();
});

// TC-E2E-LIQ-003: each slider commit is one upsert, i.e. one History step.
it("commits one layer upsert, holds at the eye ceiling once, then lets it pass", async () => {
  const { upsert } = await setup({ chin: 5 });
  const eyes = screen.getByRole<HTMLInputElement>("slider", { name: leaf(viMessages, "eye_size").label });
  await fireEvent.change(eyes, { target: { value: "80" } });
  await waitFor(() => expect(upsert).toHaveBeenCalledTimes(1));
  expect(upsert.mock.calls[0][1]).toMatchObject({
    id: "liq", type: "liquify_face", params: { chin: 5, eye_size: 33 },
    faceRef: { faceId: face.faceId, bboxNorm: [0.1, 0.2, 0.3, 0.4] },
  });
  expect(eyes.value).toBe("33");
});

it("resets the whole face", async () => {
  const { upsert } = await setup({ chin: 5, smile: 10 });
  await fireEvent.click(screen.getByRole("button", { name: leaf(viMessages, "reset_face").label }));
  await waitFor(() => expect(upsert).toHaveBeenCalled());
  expect(upsert.mock.calls[0][1].params).toMatchObject({ chin: 0, smile: 0, face_width: 0 });
});

it("disables the sliders of a profile face with the reason", async () => {
  await setup({}, { face: { ...face, quality: { ...face.quality, profile: true } } });
  expect(screen.getByRole<HTMLInputElement>("slider", { name: leaf(viMessages, "chin").label }).disabled).toBe(true);
  expect(screen.getByText(viMessages.common.liquify.info_face_profile)).toBeTruthy();
});

// TC-E2E-LIQ-004
it("toggles the brush with L and the overlay with Shift+L without writing params", async () => {
  const setSkinTool = vi.fn(() => true);
  const overlay = vi.spyOn(commands, "retLiquifyOverlay").mockResolvedValue(ok({
    faceId: face.faceId, controlPoints: [[0.2, 0.3]], ellipsePoints: [[0.1, 0.1], [0.4, 0.4]],
  }));
  vi.spyOn(commands, "geomViewMap").mockResolvedValue(ok({ oToV: identity, version: 1 } as never));
  const { upsert } = await setup({}, { setSkinTool });
  const push = screen.getByRole("button", { name: leaf(viMessages, "push_brush").label });
  await fireEvent.keyDown(window, { code: "KeyL", key: "l" });
  expect(push.getAttribute("aria-pressed")).toBe("true");
  const size = screen.getByRole<HTMLInputElement>("slider", { name: leaf(viMessages, "brush_size").label });
  const before = Number(size.value);
  await fireEvent.keyDown(window, { code: "BracketRight", key: "]" });
  expect(Number(size.value)).toBe(before + 1);
  await fireEvent.keyDown(window, { code: "KeyL", key: "L", shiftKey: true });
  await waitFor(() => expect(overlay).toHaveBeenCalledWith("s1", face.faceId));
  expect(screen.getByText(viMessages.common.liquify.overlay_on)).toBeTruthy();
  expect(upsert).not.toHaveBeenCalled();
});

it("draws post-warp control points and the ellipse", () => {
  const ctx = {
    beginPath: vi.fn(), moveTo: vi.fn(), lineTo: vi.fn(), closePath: vi.fn(), stroke: vi.fn(), fillRect: vi.fn(),
  } as unknown as CanvasRenderingContext2D;
  drawLiquifyOverlay(ctx, { controlPoints: [[0.5, 0.5]], ellipsePoints: [[0, 0], [1, 1]] }, (u, v) => [u * 100, v * 100]);
  expect(ctx.fillRect).toHaveBeenCalledWith(48, 48, 4, 4);
  expect(ctx.lineTo).toHaveBeenCalledWith(100, 100);
});

// TC-E2E-LIQ-003: one stroke is begin → append → end, dabs in long-edge units of frame O.
it("sends one stroke per drag with push deltas", async () => {
  vi.spyOn(commands, "geomViewMap").mockResolvedValue(ok({ oToV: identity, version: 1 } as never));
  const begin = vi.spyOn(commands, "retLiquifyBrushBegin").mockResolvedValue(ok({ strokeId: "s1/1" }));
  const append = vi.spyOn(commands, "retLiquifyBrushAppend").mockResolvedValue(ok({ foldLimited: false, clamped: false }));
  const end = vi.spyOn(commands, "retLiquifyBrushEnd").mockResolvedValue(ok({ layerId: "m", paramsVersion: 2, sizeWarning: false }));
  const ended = vi.fn();
  const tool = createLiquifyTool({
    sessionId: "s1", size: { width: 400, height: 200 }, brush: () => "push", radius: () => 0.05, pressure: () => 30,
    overlay: () => undefined, onstroke: ended, onerror: (error) => { throw error; }, deactivate: () => {},
  });
  const at = (u: number, v: number) => ({ u, v, buttons: 1, shift: false, alt: false });
  tool.onPointerDown(at(0.25, 0.5));
  tool.onPointerMove(at(0.5, 0.5));
  tool.onPointerUp(at(0.5, 0.5));
  await waitFor(() => expect(ended).toHaveBeenCalledWith(false));
  expect(begin).toHaveBeenCalledExactlyOnceWith("s1", "push", 0.05, 30);
  expect(append.mock.calls.flatMap((call) => call[1])).toEqual([
    { x: 0.25, y: 0.25, dx: 0, dy: 0 }, { x: 0.5, y: 0.25, dx: 0.25, dy: 0 },
  ]);
  expect(end).toHaveBeenCalledExactlyOnceWith("s1/1");
});

// TC-E2E-LIQ-002
it("asks before applying face changes and reports counts; Escape cancels", async () => {
  const onconfirm = vi.fn();
  const oncancel = vi.fn();
  render(ConfirmFaceChange, { props: { images: 5, faces: 5, level: 40, onconfirm, oncancel } });
  const dialog = screen.getByRole("dialog", { name: viMessages.common.liquify.confirm_apply_title });
  expect(dialog.textContent).toContain("5");
  expect(dialog.textContent).toContain("40");
  await fireEvent.keyDown(dialog, { key: "Escape" });
  expect(oncancel).toHaveBeenCalledOnce();
  expect(onconfirm).not.toHaveBeenCalled();
  await fireEvent.click(screen.getByRole("button", { name: viMessages.common.liquify.confirm_apply_yes }));
  expect(onconfirm).toHaveBeenCalledOnce();
});
