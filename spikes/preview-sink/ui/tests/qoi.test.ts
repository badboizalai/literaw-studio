// TC-UNIT-SPKPRV-003 (QOI, JS half): fixtures are encoded by Rust (`sink/protocol.rs`
// `qoi_fixtures_match_encoder`) and must decode bit-exact here.
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { QoiFrameSource, type UrlFrameEvent } from "../src/lib/frameSource/qoi";
import { decodeQoi } from "../src/lib/frameSource/qoiDecode";

function make(w: number, h: number, f: (x: number, y: number) => number[]): Uint8Array {
  const out = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) out.set(f(x, y), (y * w + x) * 4);
  return out;
}

const IMAGES: [string, number, number, Uint8Array][] = [
  ["gradient", 64, 48, make(64, 48, (x, y) => [x, y, (x + y) & 255, 255])],
  [
    "noise",
    31,
    17,
    make(31, 17, (x, y) => {
      const v = Math.imul(y * 31 + x, 0x9e3779b1) >>> 0;
      return [v & 255, (v >>> 8) & 255, (v >>> 16) & 255, v >>> 24];
    }),
  ],
  [
    "flat",
    200,
    3,
    make(200, 3, (x) => (x < 150 ? [10, 20, 30, 255] : [(x % 3) * 90, 0, 0, 255])),
  ],
];

const fixture = (name: string) =>
  new Uint8Array(readFileSync(`${process.cwd()}/tests/fixtures/${name}.qoi`));

describe("TC-UNIT-SPKPRV-003 QOI", () => {
  it.each(IMAGES)("decodes %s bit-exact", (name, w, h, px) => {
    const img = decodeQoi(fixture(name));
    expect([img.width, img.height]).toEqual([w, h]);
    expect(img.data).toEqual(px);
  });

  it("rejects non-QOI and truncated input", () => {
    expect(() => decodeQoi(new Uint8Array(32))).toThrow("not a QOI");
    const bytes = fixture("gradient");
    expect(() => decodeQoi(bytes.subarray(0, 40))).toThrow("truncated");
  });
});

describe("protocol FrameSource", () => {
  it("fetches only the newest pending frame and never goes back in gen", async () => {
    let emit!: (ev: UrlFrameEvent) => void;
    const fetched: string[] = [];
    let unblock!: () => void;
    const gate = new Promise<void>((r) => (unblock = r));
    const source = new QoiFrameSource("s", {
      async subscribe(on) {
        emit = on;
        return () => {};
      },
      async fetchBytes(url) {
        fetched.push(url);
        await gate;
        return fixture("gradient").slice().buffer;
      },
    });
    const gens: number[] = [];
    await source.start((meta) => gens.push(meta.gen));
    const ev = (gen: number): UrlFrameEvent => ({
      sessionId: "s",
      gen,
      paramsVersion: gen,
      w: 64,
      h: 48,
      level: 0,
      final: false,
      url: `literaw://frame/s/${gen}`,
    });
    emit(ev(1));
    emit(ev(2));
    emit(ev(3));
    unblock();
    await vi.waitFor(() => expect(gens).toEqual([1, 3]));
    emit(ev(2));
    await new Promise((r) => setTimeout(r, 0));
    expect(fetched).toEqual(["literaw://frame/s/1", "literaw://frame/s/3"]);
  });
});
