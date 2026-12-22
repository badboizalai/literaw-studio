import { afterEach, describe, expect, it, vi } from "vitest";
import { FrameHolder, parsePreviewFrame, type FrameMeta } from "../../src/lib/canvas/frames";

const meta = (gen: number, over: Partial<FrameMeta> = {}): FrameMeta => ({
  sessionId: "s1",
  gen,
  version: 1,
  w: 2,
  h: 1,
  level: 0,
  ...over,
});
const px = (value: number, length = 8) => new Uint8Array(length).fill(value);

afterEach(() => vi.restoreAllMocks());

// TC-UNIT-VIEW-001
describe("FrameHolder", () => {
  it("keeps gen 12 out of 10, 12, 11 and drops another session", () => {
    const held = new FrameHolder("s1");
    expect(held.accept(meta(10), px(10))).toBe(true);
    expect(held.accept(meta(12), px(12))).toBe(true);
    expect(held.accept(meta(11), px(11))).toBe(false);
    expect(held.accept(meta(99, { sessionId: "s2" }), px(99))).toBe(false);
    expect(held.full).toEqual({ meta: meta(12), px: px(12) });
  });

  it("accepts a refined frame of the same gen", () => {
    const held = new FrameHolder("s1");
    held.accept(meta(5, { level: 3 }), px(1));
    expect(held.accept(meta(5, { level: 2 }), px(2))).toBe(true);
    expect(held.full?.meta.level).toBe(2);
  });

  it("copies the pixels, which the source may reuse after the callback", () => {
    const held = new FrameHolder("s1");
    const shared = px(7);
    held.accept(meta(1), shared);
    shared.fill(0);
    expect(held.full?.px).toEqual(px(7));
  });

  it("keeps the full image under a roi frame until a newer full image arrives", () => {
    const held = new FrameHolder("s1");
    held.accept(meta(1), px(1));
    held.accept(meta(2, { roi: { x: 0, y: 0, w: 2, h: 1 } }), px(2));
    expect([held.full?.meta.gen, held.detail?.meta.gen]).toEqual([1, 2]);
    held.accept(meta(3), px(3));
    expect([held.full?.meta.gen, held.detail]).toEqual([3, null]);
  });

  it.each([
    ["short", meta(2), px(9, 7)],
    ["long", meta(2), px(9, 9)],
    ["empty", meta(2, { w: 0 }), px(9, 0)],
  ])("rejects a %s pixel buffer and keeps the last frame", (_name, m, pixels) => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const held = new FrameHolder("s1");
    held.accept(meta(1), px(1));
    expect(held.accept(m, pixels)).toBe(false);
    expect(held.full?.meta.gen).toBe(1);
    expect(warn).toHaveBeenCalledOnce();
  });
});

/** PREVIEW_FRAME_C, laid out by hand from SPEC-F04 contracts/binary-frames.md §1–2. */
function wire(kind = 4, bodyLen = 18): ArrayBuffer {
  const v = new DataView(new ArrayBuffer(16 + bodyLen));
  v.setUint32(0, 0x4c524157);
  v.setUint16(4, 1, true);
  v.setUint8(6, kind);
  v.setUint32(12, bodyLen, true);
  if (bodyLen >= 16) {
    v.setUint32(16, 70000, true); // gen
    v.setUint32(20, 80000, true); // version
    v.setUint16(24, 2560, true);
    v.setUint16(26, 1440, true);
    v.setUint8(28, 3); // level
    v.setUint8(29, 2); // codec
    v.setUint8(32, 0xaa);
    v.setUint8(33, 0xbb);
  }
  return v.buffer;
}

describe("parsePreviewFrame", () => {
  it("reads the PREVIEW_FRAME_C body", () => {
    expect(parsePreviewFrame("s1", wire())).toEqual({
      meta: { sessionId: "s1", gen: 70000, version: 80000, w: 2560, h: 1440, level: 3 },
      codec: 2,
      data: new Uint8Array([0xaa, 0xbb]),
    });
  });

  it("returns null for another kind, a truncated body or a bad header", () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(parsePreviewFrame("s1", wire(1))).toBeNull();
    expect(parsePreviewFrame("s1", wire(4, 15))).toBeNull();
    expect(parsePreviewFrame("s1", new ArrayBuffer(4))).toBeNull();
  });
});
