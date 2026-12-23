import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../locales/vi.json";
import { setLocale } from "../../src/lib/i18n";
import { FrameKind, parseHeader } from "../../src/lib/ipc/frames";
import { decodeHistogram } from "../../src/lib/develop/histogram/decode";
import Histogram from "../../src/lib/develop/histogram/Histogram.svelte";
import { clippingShortcut, clipState } from "../../src/lib/develop/histogram/regions";
import { createShortcutRegistry } from "../../src/lib/shell/registry/shortcuts";

const text = viJson.edit.histogram;

/** HISTOGRAM frame (F04 binary-frames §1–2); `set` = [channel, bin, count]. */
function frame(set: [number, number, number][] = [], { kind = FrameKind.Histogram as number, bins = 256, channels = 4 } = {}) {
  const buf = new ArrayBuffer(16 + 8 + 4 * 256 * 4);
  const v = new DataView(buf);
  v.setUint32(0, 0x4c524157);
  v.setUint16(4, 1, true);
  v.setUint8(6, kind);
  v.setUint32(12, buf.byteLength - 16, true);
  v.setUint32(16, 7, true);
  v.setUint16(20, bins, true);
  v.setUint16(22, channels, true);
  for (const [c, bin, n] of set) v.setUint32(24 + (c * 256 + bin) * 4, n, true);
  return buf;
}
const decoded = (...set: [number, number, number][]) => decodeHistogram(parseHeader(frame(set))!.body)!;

// TC-UNIT-HIST-001
describe("decodeHistogram", () => {
  it("reads version and the four channels", () => {
    const h = decoded([0, 0, 1], [1, 5, 2], [2, 255, 3], [3, 128, 4]);
    expect([h.version, h.bins, h.r[0], h.g[5], h.b[255], h.l[128]]).toEqual([7, 256, 1, 2, 3, 4]);
    expect(h.r).toHaveLength(256);
  });

  it("returns null for a damaged body", () => {
    const body = parseHeader(frame())!.body;
    const cut = new DataView(body.buffer, body.byteOffset, body.byteLength - 4);
    expect(decodeHistogram(cut)).toBeNull();
    expect(decodeHistogram(new DataView(new ArrayBuffer(3)))).toBeNull();
    expect(decodeHistogram(parseHeader(frame([], { bins: 128 }))!.body)).toBeNull();
    expect(decodeHistogram(parseHeader(frame([], { channels: 3 }))!.body)).toBeNull();
  });
});

// TC-UNIT-DEVUI-011 (DEC-099)
describe("clipState", () => {
  it("highlights: any of R, G, B at 255; luma alone does not count", () => {
    expect(clipState(decoded([0, 255, 1])).highlights).toBe(true);
    expect(clipState(decoded([3, 255, 1])).highlights).toBe(false);
  });

  it("shadows: all of R, G, B at 0", () => {
    expect(clipState(decoded([0, 0, 1], [1, 0, 1])).shadows).toBe(false);
    expect(clipState(decoded([0, 0, 1], [1, 0, 1], [2, 0, 1])).shadows).toBe(true);
  });
});

// TC-UNIT-DEVUI-011
describe("Histogram", () => {
  let push: (buf: ArrayBuffer) => void;
  let draws: number;
  const stop = vi.fn();
  const source = { start: async (cb: (buf: ArrayBuffer) => void) => void (push = cb), stop };

  beforeEach(async () => {
    vi.useFakeTimers();
    draws = 0;
    stop.mockClear();
    const ctx = new Proxy({} as Record<string, unknown>, {
      get: (o, k) => (k === "clearRect" ? () => draws++ : (o[k as string] ?? (() => {}))),
    });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as never);
    await setLocale("vi");
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  function mount(props: Record<string, unknown> = {}) {
    return render(Histogram, {
      props: { sessionId: "s1", source, onToggleClipping: () => {}, ...props },
    });
  }
  const run = async (ms: number) => {
    await vi.advanceTimersByTimeAsync(ms);
    await tick();
  };

  it("draws within 50 ms of a frame and ignores damaged or foreign frames", async () => {
    mount();
    await run(1);
    const before = draws;
    push(frame([[0, 10, 1]]));
    await run(50);
    expect(draws).toBe(before + 1);
    push(new ArrayBuffer(3));
    push(frame([], { kind: FrameKind.MaskPreview }));
    vi.spyOn(console, "warn").mockImplementation(() => {});
    await run(200);
    expect(draws).toBe(before + 1);
  });

  it("draws at most 10 times a second while dragging, and at once when the drag ends", async () => {
    const { rerender } = mount({ interactive: true });
    await run(200);
    const before = draws;
    // 950 ms of frames: draws at 0, 100 … 900 ms
    for (let i = 0; i < 95; i++) {
      push(frame([[0, i, 1]]));
      await run(10);
    }
    expect(draws - before).toBeLessThanOrEqual(10);
    expect(draws - before).toBeGreaterThanOrEqual(9);
    await run(200);
    push(frame([[0, 1, 1]]));
    await run(1);
    const mid = draws;
    push(frame([[0, 2, 1]]));
    await rerender({ interactive: false });
    await run(1);
    expect(draws).toBe(mid + 1);
  });

  it("announces the triangles and toggles the overlay", async () => {
    const onToggleClipping = vi.fn();
    const { getByRole, rerender } = mount({ onToggleClipping });
    await run(1);
    const high = () => getByRole("button", { name: text.has_clipped_highlights.label });
    expect(() => high()).toThrow();
    getByRole("button", { name: text.clip_highlights.label });
    push(frame([[0, 255, 1], [0, 0, 1], [1, 0, 1], [2, 0, 1]]));
    await run(1);
    expect(high().getAttribute("aria-pressed")).toBe("false");
    await fireEvent.click(high());
    await fireEvent.click(getByRole("button", { name: text.has_clipped_shadows.label }));
    expect(onToggleClipping).toHaveBeenCalledTimes(2);
    await rerender({ clipping: true });
    expect(high().getAttribute("aria-pressed")).toBe("true");
  });

  it("toggles the overlay with J through the shortcut registry", () => {
    const toggle = vi.fn();
    const registry = createShortcutRegistry((k) => k);
    registry.register(clippingShortcut(toggle));
    const e = new KeyboardEvent("keydown", { code: "KeyJ", cancelable: true });
    expect(registry.dispatch(e, { module: "edit", inTextInput: false, composing: false })).toBe(true);
    expect(toggle).toHaveBeenCalledOnce();
  });

  it("closes the channel on unmount", async () => {
    const { unmount } = mount();
    await run(1);
    unmount();
    expect(stop).toHaveBeenCalledOnce();
  });

  // AC-U03-12: readout (REQ-U03-17)
  it("reads the pixel under the cursor at most 20 times a second and hides on leave", async () => {
    const pixelInfo = vi.fn(async (u: number) => [Math.round(u * 100), 2, 3] as const);
    const { queryByTestId, rerender } = mount({ pixelInfo, cursor: null });
    for (let i = 0; i < 100; i++) {
      await rerender({ cursor: { u: i / 100, v: 0.5 } });
      await run(10);
    }
    await run(100);
    expect(pixelInfo.mock.calls.length).toBeLessThanOrEqual(22);
    expect(pixelInfo).toHaveBeenLastCalledWith(0.99, 0.5);
    expect(queryByTestId("readout")?.textContent?.replace(/\s+/g, " ")).toContain("R 99 G 2 B 3");
    await rerender({ cursor: null });
    await run(100);
    expect(queryByTestId("readout")).toBeNull();
  });

  it("drops a readout that answers after the cursor left", async () => {
    let answer!: (v: readonly [number, number, number]) => void;
    const pixelInfo = () => new Promise<readonly [number, number, number]>((r) => (answer = r));
    const { queryByTestId, rerender } = mount({ pixelInfo, cursor: { u: 0, v: 0 } });
    await run(60);
    await rerender({ cursor: null });
    answer([1, 2, 3]);
    await run(1);
    expect(queryByTestId("readout")).toBeNull();
  });
});
