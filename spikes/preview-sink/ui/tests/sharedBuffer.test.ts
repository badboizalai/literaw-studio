// TC-INT-SPKPRV-003 (JS side): slot ownership, no time-travel, release after upload.
import { describe, expect, it } from "vitest";
import { FRAME_HEADER_MAGIC, FRAME_HEADER_SIZE, encodeFrameHeader } from "../src/lib/header";
import {
  SharedBufferFrameSource,
  type SharedBufferTransport,
  type SlotEvent,
} from "../src/lib/frameSource/sharedBuffer";

function fakeTransport() {
  let onBuffer: (slot: number, buf: ArrayBuffer) => void = () => {};
  let onFrame: (ev: SlotEvent) => void = () => {};
  const released: number[] = [];
  const transport: SharedBufferTransport = {
    onBuffer(cb) {
      onBuffer = cb;
      return () => {};
    },
    async onFrame(cb) {
      onFrame = cb;
      return () => {};
    },
    release(slot) {
      released.push(slot);
    },
  };
  return {
    transport,
    released,
    post: (slot: number, buf: ArrayBuffer) => onBuffer(slot, buf),
    frame: (ev: SlotEvent) => onFrame(ev),
  };
}

function slotBuffer(gen: number, w: number, h: number, fill: number): ArrayBuffer {
  const buf = new ArrayBuffer(FRAME_HEADER_SIZE + w * h * 4);
  const bytes = new Uint8Array(buf);
  bytes.set(
    encodeFrameHeader({
      magic: FRAME_HEADER_MAGIC,
      width: w,
      height: h,
      stride: w * 4,
      format: 1,
      isFinal: false,
      hasDirty: false,
      gen,
      paramsVersion: gen * 10,
    }),
  );
  bytes.fill(fill, FRAME_HEADER_SIZE);
  return buf;
}

const ev = (slot: number, gen: number): SlotEvent => ({
  sessionId: "spike-0",
  gen,
  paramsVersion: gen * 10,
  slot,
  w: 2,
  h: 2,
  level: 0,
  final: false,
});

describe("SharedBufferFrameSource", () => {
  it("delivers a zero-copy view of the posted slot and releases it after the callback", async () => {
    const t = fakeTransport();
    const src = new SharedBufferFrameSource("spike-0", t.transport);
    const seen: Array<{ gen: number; px: number[]; releasedDuringCb: number }> = [];
    await src.start((meta, px) => {
      const bytes = px as Uint8Array;
      seen.push({ gen: meta.gen, px: [...bytes], releasedDuringCb: t.released.length });
      expect(meta.paramsVersion).toBe(meta.gen * 10);
      expect(meta.bytesReceived).toBe(0);
    });
    t.post(1, slotBuffer(5, 2, 2, 7));
    t.frame(ev(1, 5));

    expect(seen).toEqual([{ gen: 5, px: new Array(16).fill(7), releasedDuringCb: 0 }]);
    expect(t.released).toEqual([1]);
  });

  it("drops (and releases) frames older than the last shown gen and unknown slots", async () => {
    const t = fakeTransport();
    const src = new SharedBufferFrameSource("spike-0", t.transport);
    const gens: number[] = [];
    await src.start((meta) => gens.push(meta.gen));
    t.post(0, slotBuffer(9, 2, 2, 1));
    t.post(2, slotBuffer(8, 2, 2, 1));
    t.frame(ev(0, 9));
    t.frame(ev(2, 8)); // time-travel
    t.frame(ev(1, 10)); // slot never posted

    expect(gens).toEqual([9]);
    expect(t.released).toEqual([0, 2, 1]);
  });

  it("releases the slot even when the callback throws, and ignores frames after stop", async () => {
    const t = fakeTransport();
    const src = new SharedBufferFrameSource("spike-0", t.transport);
    await src.start(() => {
      throw new Error("upload failed");
    });
    t.post(0, slotBuffer(1, 2, 2, 0));
    expect(() => t.frame(ev(0, 1))).toThrow("upload failed");
    expect(t.released).toEqual([0]);

    src.stop();
    t.frame(ev(0, 2));
    expect(t.released).toEqual([0]);
  });
});
