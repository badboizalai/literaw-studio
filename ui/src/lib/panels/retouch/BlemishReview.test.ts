import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CanvasTool } from "../../canvas/tools/CanvasToolHost";
import { DevelopParamStore } from "../../develop/params/paramStore.svelte";
import { initI18n } from "../../i18n";
import { commands, events, type BlemishProposalDto, type FaceSummaryDto } from "../../ipc/bindings";
import BlemishReview, { blemishShape, drawBlemishOverlay } from "./BlemishReview.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  initI18n("vi");
});

const ok = <T,>(data: T) => ({ status: "ok" as const, data });
const face: FaceSummaryDto = {
  faceId: "f000000000000001",
  bbox: { x: 0.2, y: 0.15, w: 0.4, h: 0.5 },
  confidence: 0.99,
  sizeClass: "large",
  quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
  landmarksCount: 478,
};
const proposals: BlemishProposalDto[] = [
  { id: "aaaaaaaaaaaa", faceId: face.faceId, x: 0.35, y: 0.3, r: 0.01, kind: "acne", score: 0.92, keepDefault: false, selected: true },
  { id: "bbbbbbbbbbbb", faceId: face.faceId, x: 0.42, y: 0.34, r: 0.012, kind: "dark_spot", score: 0.74, keepDefault: false, selected: false },
  { id: "cccccccccccc", faceId: face.faceId, x: 0.48, y: 0.38, r: 0.014, kind: "mole", score: 0.88, keepDefault: true, selected: false },
];

async function setup(layers: unknown[] = []) {
  const store = new DevelopParamStore("s1", []);
  vi.spyOn(commands, "devGetParams").mockResolvedValue(ok({
    params: { retouch: { layers } },
    paramsVersion: 1,
    sourceKind: "raw",
  }));
  vi.spyOn(commands, "geomViewMap").mockResolvedValue(ok({
    oToV: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    crop: { x: 0, y: 0, w: 1, h: 1 },
    version: 1,
  }));
  await store.load();
  let activeTool: CanvasTool | null = null;
  const setSkinTool = vi.fn((tool: CanvasTool | null) => {
    activeTool = tool;
    return true;
  });
  const view = render(BlemishReview, { props: { store, face, setSkinTool } });
  return { ...view, store, setSkinTool, getTool: () => activeTool };
}

describe("BlemishReview", () => {
  // TC-E2E-BLM-001
  it("detects proposals, updates overlay on toggle, commits selected and deselected ids, and edits amounts", async () => {
    type MockLayer = { id: string; type: string; auto?: boolean; face_ref?: unknown; ai?: unknown; params: Record<string, unknown> };
    let layers: MockLayer[] = [];
    const store = new DevelopParamStore("s1", []);
    vi.spyOn(commands, "devGetParams").mockImplementation(async () => ok({
      params: { retouch: { layers } },
      paramsVersion: 1,
      sourceKind: "raw",
    }));
    vi.spyOn(commands, "geomViewMap").mockResolvedValue(ok({
      oToV: [1, 0, 0, 0, 1, 0, 0, 0, 1],
      crop: { x: 0, y: 0, w: 1, h: 1 },
      version: 1,
    }));
    const detect = vi.spyOn(commands, "retBlemishDetect").mockResolvedValue(ok({
      detectionId: "det-1",
      proposals,
      skipped: [],
    }));
    const apply = vi.spyOn(commands, "retBlemishApply").mockImplementation(async () => {
      layers = [{
        id: "blem-1",
        type: "blemish",
        auto: false,
        face_ref: { faceId: face.faceId, bboxNorm: [0.2, 0.15, 0.4, 0.5] },
        ai: { task: "face_parts", classes: ["face_skin", "protect"], model: "face_parts@1", capability: "cpu" },
        params: {
          amount: 100,
          sensitivity: 50,
          keep_moles: true,
          keep_freckles: true,
          spots: [
            { id: "bbbbbbbbbbbb", x: 0.42, y: 0.34, r: 0.012, kind: "dark_spot", selected: true, src: { x: 0.45, y: 0.34 } },
            { id: "aaaaaaaaaaaa", x: 0.35, y: 0.3, r: 0.01, kind: "acne", selected: false },
          ],
        },
      }];
      return ok({
        layerIds: ["blem-1"],
        paramsVersion: 2,
        applied: 1,
        skippedSpots: [{ id: "dddddddddddd", reason: "no_source" as const }],
        metrics: [],
      });
    });
    const upsert = vi.spyOn(commands, "retLayerUpsert").mockImplementation(async (_sid, layer) => {
      if (layer.type === "dark_circle") {
        layers = [...layers.filter((l) => l.type !== "dark_circle"), {
          id: "dc-1",
          type: "dark_circle",
          auto: false,
          face_ref: layer.faceRef,
          ai: layer.ai,
          params: (layer.params ?? {}) as Record<string, unknown>,
        }];
      } else {
        layers = layers.map((l) => (l.id === layer.id ? { ...l, params: { ...l.params, ...(layer.params as Record<string, unknown>) } } : l));
      }
      return ok({
        layerId: layer.id ?? "dc-1",
        paramsVersion: 3,
        metrics: [{
          faceId: face.faceId,
          trs: 1,
          trsReliable: true,
          entropyRatio: 1,
          chromaVarRatio: 1,
          unevenReduction: 0,
          meanDl: 0,
          meanDlab: [0, 0, 0],
          faceNeckDe: null,
          smoothingPct: 0,
          levelEffective: 0,
          mode: null,
          blemishHealed: 1,
          healAreaPct: 0.2,
          wrinkleFactor: 0,
          darkCircleDl: 0,
          tonePreset: null,
          toneAmount: 0,
        }],
        scaleFallback: false,
        featureNotices: [],
        liquifyNotices: [],
      });
    });
    await store.load();
    const setSkinTool = vi.fn(() => true);
    const { container } = render(BlemishReview, { props: { store, face, setSkinTool } });

    const detectBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="retouch.heal.auto_detect"]')!;
    await fireEvent.click(detectBtn);
    await waitFor(() => expect(detect).toHaveBeenCalledWith("s1", 50, true, true, [face.faceId]));
    await waitFor(() => expect(setSkinTool).toHaveBeenCalled());

    // Deselect spot 1 (acne, selected by default) and select spot 2 (dark_spot)
    const items = await screen.findAllByRole("checkbox");
    expect(items).toHaveLength(3);
    expect(items[0].getAttribute("aria-checked")).toBe("true");
    expect(items[1].getAttribute("aria-checked")).toBe("false");
    expect(items[2].getAttribute("aria-checked")).toBe("false");

    const callsBeforeToggle = setSkinTool.mock.calls.length;
    await fireEvent.click(items[0]);
    await fireEvent.click(items[1]);
    expect(setSkinTool.mock.calls.length).toBeGreaterThan(callsBeforeToggle);

    const applyBtn = container.querySelector<HTMLButtonElement>('button[data-help-key="retouch.heal.apply"]')!;
    await fireEvent.click(applyBtn);
    await waitFor(() => expect(apply).toHaveBeenCalledWith("s1", "det-1", ["bbbbbbbbbbbb"], ["aaaaaaaaaaaa"]));

    // Info message for skipped spot with no_source
    await waitFor(() => expect(screen.getByText(/không tìm thấy vùng da nguồn/i)).toBeTruthy());

    // Blemish amount slider appears after apply
    const blemishAmount = await waitFor(() => {
      const el = container.querySelector<HTMLInputElement>('input[data-help-key="retouch.heal.blemish_amount"]');
      expect(el).toBeTruthy();
      return el!;
    });
    await fireEvent.input(blemishAmount, { target: { value: "75" } });
    await fireEvent.change(blemishAmount);
    await waitFor(() => expect(upsert).toHaveBeenCalledWith("s1", expect.objectContaining({
      id: "blem-1",
      type: "blemish",
      params: { amount: 75 },
    })));

    // Dark circle slider creates/updates dark_circle layer and reports no_reference when darkCircleDl === 0
    const darkAmount = container.querySelector<HTMLInputElement>('input[data-help-key="retouch.skin.dark_circle_amount"]')!;
    await fireEvent.input(darkAmount, { target: { value: "40" } });
    await fireEvent.change(darkAmount);
    await waitFor(() => expect(upsert).toHaveBeenCalledWith("s1", expect.objectContaining({
      type: "dark_circle",
      faceRef: { faceId: face.faceId, bboxNorm: [0.2, 0.15, 0.4, 0.5] },
      params: { amount: 40 },
    })));
    await waitFor(() => expect(screen.getByText(/Không đủ vùng má tham chiếu/i)).toBeTruthy());
  });

  // TC-E2E-BLM-001 (async job + cancel)
  it("handles async jobId detection via job://done event", async () => {
    let doneCb: ((ev: { payload: { jobId: string; summary: unknown } }) => void) | undefined;
    vi.spyOn(events.jobDone, "listen").mockImplementation(async (cb) => {
      doneCb = cb as typeof doneCb;
      return () => {};
    });
    vi.spyOn(events.jobFailed, "listen").mockResolvedValue(() => {});
    vi.spyOn(events.jobCancelled, "listen").mockResolvedValue(() => {});
    vi.spyOn(commands, "retBlemishDetect").mockResolvedValue(ok({ jobId: "job-42" }));

    const { container } = await setup();
    await fireEvent.click(container.querySelector('button[data-help-key="retouch.heal.auto_detect"]')!);
    await waitFor(() => expect(doneCb).toBeDefined());
    doneCb!({
      payload: {
        jobId: "job-42",
        summary: { detectionId: "det-async", proposals: [proposals[0]], skipped: [] },
      },
    });
    const items = await screen.findAllByRole("checkbox");
    expect(items).toHaveLength(1);
  });

  // TC-E2E-BLM-002
  it.each(["vi", "en"] as const)("exposes accessible labels, shapes, Space toggle, and 4-field tooltips in %s", async (locale) => {
    initI18n(locale);
    const { default: messages } = locale === "vi"
      ? await import("../../../../../locales/vi.json")
      : await import("../../../../../locales/en.json");
    vi.spyOn(commands, "retBlemishDetect").mockResolvedValue(ok({
      detectionId: "det-a11y",
      proposals,
      skipped: [],
    }));
    const { container } = await setup([{
      id: "blem-1",
      type: "blemish",
      auto: false,
      face_ref: { faceId: face.faceId, bboxNorm: [0.2, 0.15, 0.4, 0.5] },
      ai: { task: "face_parts", classes: ["face_skin", "protect"], model: "face_parts@1", capability: "cpu" },
      params: { amount: 80, spots: [] },
    }]);

    // Verify all R02 control keys have 4 fields, tooltip_short <= 80, and auto_detect is heuristic (not AI)
    const heal = messages.retouch.heal;
    const skin = messages.retouch.skin;
    expect(heal.auto_detect.tooltip_long).not.toMatch(/\bAI\b/);
    for (const leaf of [
      heal.auto_detect,
      heal.sensitivity,
      heal.blemish_amount,
      heal.apply,
      skin.acne,
      skin.dark_circle,
      skin.dark_circle_amount,
    ]) {
      expect(leaf).toEqual({
        label: expect.any(String),
        tooltip_short: expect.any(String),
        tooltip_long: expect.any(String),
        guide_anchor: expect.any(String),
      });
      expect(leaf.tooltip_short.length).toBeLessThanOrEqual(80);
    }

    // Trigger detection and inspect list accessibility + shapes
    await fireEvent.click(container.querySelector('button[data-help-key="retouch.heal.auto_detect"]')!);
    const list = await screen.findByRole("list", { name: messages.common.blemish.list_label });
    const items = within(list).getAllByRole("checkbox");
    expect(items).toHaveLength(3);

    // Accessible name contains kind, confidence %, and selection/keep state
    expect(items[0].getAttribute("aria-label")).toContain(messages.common.blemish.kind_acne);
    expect(items[0].getAttribute("aria-label")).toContain("92%");
    expect(items[0].getAttribute("aria-label")).toContain(messages.common.blemish.state_selected);

    expect(items[1].getAttribute("aria-label")).toContain(messages.common.blemish.kind_dark_spot);
    expect(items[1].getAttribute("aria-label")).toContain("74%");
    expect(items[1].getAttribute("aria-label")).toContain(messages.common.blemish.state_unselected);

    expect(items[2].getAttribute("aria-label")).toContain(messages.common.blemish.kind_mole);
    expect(items[2].getAttribute("aria-label")).toContain("88%");
    expect(items[2].getAttribute("aria-label")).toContain(messages.common.blemish.state_keep);

    // Shapes match status: filled-circle = selected, hollow-circle = unselected, triangle = keep
    expect(items[0].querySelector("[data-shape]")?.getAttribute("data-shape")).toBe("filled-circle");
    expect(items[1].querySelector("[data-shape]")?.getAttribute("data-shape")).toBe("hollow-circle");
    expect(items[2].querySelector("[data-shape]")?.getAttribute("data-shape")).toBe("triangle");

    // Space toggles selection and updates shape immediately
    await fireEvent.keyDown(items[2], { key: " " });
    expect(items[2].getAttribute("aria-checked")).toBe("true");
    expect(items[2].querySelector("[data-shape]")?.getAttribute("data-shape")).toBe("filled-circle");
    await fireEvent.keyDown(items[2], { key: " " });
    expect(items[2].getAttribute("aria-checked")).toBe("false");
    expect(items[2].querySelector("[data-shape]")?.getAttribute("data-shape")).toBe("triangle");
  });

  // TC-E2E-BLM-002 (canvas overlay draw helper)
  it("draws distinct canvas shapes for selected, unselected, and kept proposals", () => {
    expect(blemishShape(proposals[0], true)).toBe("filled-circle");
    expect(blemishShape(proposals[1], false)).toBe("hollow-circle");
    expect(blemishShape(proposals[2], false)).toBe("triangle");

    const ops: string[] = [];
    const ctx = {
      save: () => ops.push("save"),
      restore: () => ops.push("restore"),
      beginPath: () => ops.push("beginPath"),
      closePath: () => ops.push("closePath"),
      arc: () => ops.push("arc"),
      moveTo: () => ops.push("moveTo"),
      lineTo: () => ops.push("lineTo"),
      fill: () => ops.push("fill"),
      stroke: () => ops.push("stroke"),
      fillStyle: "",
      strokeStyle: "",
      lineWidth: 1,
    } as unknown as CanvasRenderingContext2D;

    drawBlemishOverlay(
      ctx,
      proposals,
      new Set(["aaaaaaaaaaaa"]),
      (u, v) => [u * 100, v * 100],
      [1, 0, 0, 0, 1, 0, 0, 0, 1],
    );
    // Selected draws arc + fill + stroke; unselected draws arc + stroke; kept draws moveTo + lineTo + closePath + stroke
    expect(ops.filter((op) => op === "arc")).toHaveLength(2);
    expect(ops.filter((op) => op === "fill")).toHaveLength(1);
    expect(ops.filter((op) => op === "closePath")).toHaveLength(1);
  });
});
