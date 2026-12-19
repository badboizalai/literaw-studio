// TC-UNIT-SPKPRV-001: Unit tests for percentiles, coalescing, input<->frame matching,
// FPS calculation, 32-byte LRPF header, barcode/checksum validation, and C3 Channel adapter.
import { describe, expect, it } from "vitest";
import {
  computeDist,
  computeDisplayFps,
  isRunValid,
  matchInputsToFrames,
  percentileSorted,
  type InputEvent,
  type PresentedFrame,
} from "../src/lib/stats";
import {
  FRAME_HEADER_MAGIC,
  FRAME_HEADER_SIZE,
  decodeFrameHeader,
  encodeFrameHeader,
} from "../src/lib/header";
import {
  DEFAULT_BARCODE_CONFIG,
  checksumRegionFnv1a,
  decodeBarcodeBottomRgba,
  decodeBarcodeRgba,
  renderReferencePatternCpu,
  validateFramePixels,
} from "../src/lib/barcode";
import { ChannelRawFrameSource, type RawChannelTransport } from "../src/lib/frameSource/channelRaw";
import type { FrameMeta } from "../src/lib/frameSource/types";
import { runBenchmark } from "../src/lib/benchRunner";
import type { WebGl2PreviewView } from "../src/lib/glView";

describe("TC-UNIT-SPKPRV-001: stats & percentiles", () => {
  it("computes p50/p95/p99/max matching telemetry.rs ceil indexing", () => {
    expect(computeDist([])).toBeNull();

    const single = computeDist([12.5]);
    expect(single).toEqual({ n: 1, p50: 12.5, p95: 12.5, p99: 12.5, max: 12.5 });

    // Unsorted 1..=100
    const samples = Array.from({ length: 100 }, (_, i) => 100 - i);
    const dist = computeDist(samples);
    expect(dist).not.toBeNull();
    expect(dist!.n).toBe(100);
    // idx = ceil(99 * p): p50 -> ceil(49.5)=50 -> sorted[50]=51; p95 -> ceil(94.05)=95 -> 96; p99 -> ceil(98.01)=99 -> 100
    expect(dist!.p50).toBe(51);
    expect(dist!.p95).toBe(96);
    expect(dist!.p99).toBe(100);
    expect(dist!.max).toBe(100);
    expect(percentileSorted([1, 2, 3, 4, 5], 0.05)).toBe(2);
  });

  it("matches coalesced inputs to first presented frame with gen' >= gen", () => {
    const inputs: InputEvent[] = [
      { gen: 1, tIn: 0 },
      { gen: 2, tIn: 16.6 },
      { gen: 3, tIn: 33.2 },
      { gen: 4, tIn: 49.8 },
      { gen: 5, tIn: 66.4 },
    ];
    // Frames 2 and 4 were coalesced away; frames 1, 3, 5 were presented
    const frames: PresentedFrame[] = [
      { gen: 1, tPresent: 15.0 },
      { gen: 3, tPresent: 48.2 },
      { gen: 5, tPresent: 80.4 },
    ];

    const matched = matchInputsToFrames(inputs, frames);
    expect(matched.totalInputs).toBe(5);
    expect(matched.matchedInputs).toBe(5);
    expect(matched.coverageRatio).toBe(1);
    expect(matched.coalescedInputs).toBe(2);
    // gen 1 -> 15 - 0 = 15
    // gen 2 -> frame 3 @ 48.2 - 16.6 = 31.6
    // gen 3 -> frame 3 @ 48.2 - 33.2 = 15.0
    // gen 4 -> frame 5 @ 80.4 - 49.8 = 30.6
    // gen 5 -> frame 5 @ 80.4 - 66.4 = 14.0
    expect(matched.e2eSamplesMs.map((v) => Number(v.toFixed(1)))).toEqual([
      15.0, 31.6, 15.0, 30.6, 14.0,
    ]);
  });

  it("computes display FPS median and p5 per 1-second bucket", () => {
    // 3 full seconds: 60 fps, 50 fps, 40 fps
    const frames: PresentedFrame[] = [];
    let gen = 1;
    for (let i = 0; i < 60; i++) {
      frames.push({ gen: gen++, tPresent: i * (1000 / 60) });
    }
    for (let i = 0; i < 50; i++) {
      frames.push({ gen: gen++, tPresent: 1000 + i * (1000 / 50) });
    }
    for (let i = 0; i < 40; i++) {
      frames.push({ gen: gen++, tPresent: 2000 + i * (1000 / 40) });
    }
    // Duplicate gen should not be double-counted
    frames.push({ gen: gen - 1, tPresent: 2990 });

    const fps = computeDisplayFps(frames);
    expect(fps.median).toBe(50);
    expect(fps.p5).toBeGreaterThanOrEqual(40);
    expect(fps.p5).toBeLessThanOrEqual(50);
  });

  it("enforces REQ-F02-10 1% error validity rule", () => {
    expect(isRunValid(100, 0)).toBe(true);
    expect(isRunValid(99, 1)).toBe(true); // 1/100 = 1.0%
    expect(isRunValid(98, 2)).toBe(false); // 2/100 = 2.0%
    expect(isRunValid(0, 0)).toBe(true);
  });
});

describe("TC-UNIT-SPKPRV-001: 32-byte LRPF header & barcode validation", () => {
  it("round-trips 32-byte little-endian LRPF header and rejects malformed input", () => {
    const encoded = encodeFrameHeader({
      magic: FRAME_HEADER_MAGIC,
      width: 1920,
      height: 1080,
      stride: 7680,
      format: 1,
      isFinal: true,
      hasDirty: false,
      gen: 42,
      paramsVersion: 99,
    });
    expect(encoded.byteLength).toBe(FRAME_HEADER_SIZE);

    const decoded = decodeFrameHeader(encoded);
    expect(decoded).toEqual({
      magic: FRAME_HEADER_MAGIC,
      width: 1920,
      height: 1080,
      stride: 7680,
      format: 1,
      isFinal: true,
      hasDirty: false,
      gen: 42,
      paramsVersion: 99,
    });

    expect(() => decodeFrameHeader(new Uint8Array(16))).toThrow();
    const badMagic = new Uint8Array(encoded);
    badMagic[0] = 0;
    expect(() => decodeFrameHeader(badMagic)).toThrow();
  });

  it("decodes top/bottom barcode, checks 256x256 FNV-1a checksum, and detects tears & flips", () => {
    const w = 320;
    const h = 280;
    const gen = 0x1234_5678;
    const ref = renderReferencePatternCpu(w, h, gen, DEFAULT_BARCODE_CONFIG);

    expect(decodeBarcodeRgba(ref, w, h, w * 4, DEFAULT_BARCODE_CONFIG)).toBe(gen);
    expect(decodeBarcodeBottomRgba(ref, w, h, w * 4, DEFAULT_BARCODE_CONFIG)).toBe(gen);

    const ok = validateFramePixels(ref, w, h, w * 4, gen, gen - 1, true);
    expect(ok.badFrame).toBe(false);
    expect(ok.torn).toBe(false);
    expect(ok.timeTravel).toBe(false);

    // Tear: overwrite bottom barcode with different gen
    const tornBuf = new Uint8Array(ref);
    const other = renderReferencePatternCpu(w, h, gen + 1, DEFAULT_BARCODE_CONFIG);
    const bottomStart = (h - DEFAULT_BARCODE_CONFIG.cellPx) * w * 4;
    tornBuf.set(other.subarray(bottomStart), bottomStart);
    const tornRes = validateFramePixels(tornBuf, w, h, w * 4, gen, gen - 1, true);
    expect(tornRes.torn).toBe(true);
    expect(tornRes.badFrame).toBe(true);

    // Pixel flip inside 256x256 checksum region
    const flipped = new Uint8Array(ref);
    const idx = 20 * w * 4 + 20 * 4;
    flipped[idx] = (flipped[idx] + 1) & 0xff;
    expect(checksumRegionFnv1a(flipped, w * 4, 256, 256)).not.toBe(
      checksumRegionFnv1a(ref, w * 4, 256, 256),
    );
    const flipRes = validateFramePixels(flipped, w, h, w * 4, gen, gen - 1, true);
    expect(flipRes.badFrame).toBe(true);

    // Time travel: gen < prevGen
    const ttRes = validateFramePixels(ref, w, h, w * 4, gen, gen + 5, true);
    expect(ttRes.timeTravel).toBe(true);
  });

  it("delivers frames through C3 ChannelRawFrameSource with zero-copy pixel view", async () => {
    let emitChunk: ((buf: ArrayBuffer | Uint8Array) => void) | null = null;
    let stopped = false;

    const transport: RawChannelTransport = {
      async open(onBytes) {
        emitChunk = onBytes;
        return () => {
          stopped = true;
          emitChunk = null;
        };
      },
    };

    const source = new ChannelRawFrameSource("spike-0", transport);
    expect(source.kind).toBe("channel-raw");

    const received: Array<{ meta: FrameMeta; byteLength: number }> = [];
    await source.start((meta, px) => {
      received.push({ meta, byteLength: px instanceof Uint8Array ? px.byteLength : 0 });
    });

    const w = 256;
    const h = 32;
    const pixels = renderReferencePatternCpu(w, h, 7, DEFAULT_BARCODE_CONFIG);
    const header = encodeFrameHeader({
      magic: FRAME_HEADER_MAGIC,
      width: w,
      height: h,
      stride: w * 4,
      format: 1,
      isFinal: false,
      hasDirty: false,
      gen: 7,
      paramsVersion: 7,
    });
    const packet = new Uint8Array(FRAME_HEADER_SIZE + pixels.byteLength);
    packet.set(header, 0);
    packet.set(pixels, FRAME_HEADER_SIZE);

    emitChunk!(packet);
    expect(received).toHaveLength(1);
    expect(received[0].meta.gen).toBe(7);
    expect(received[0].meta.w).toBe(w);
    expect(received[0].meta.h).toBe(h);
    expect(received[0].byteLength).toBe(w * h * 4);

    source.stop();
    expect(stopped).toBe(true);
  });

  it("runs C3 S1 synthetic end-to-end flow and emits schema-valid JSON", async () => {
    let emitChunk: ((buf: ArrayBuffer | Uint8Array) => void) | null = null;
    const transport: RawChannelTransport = {
      async open(onBytes) {
        emitChunk = onBytes;
        return () => {
          emitChunk = null;
        };
      },
    };
    const source = new ChannelRawFrameSource("spike-test", transport);

    const w = 256;
    const h = 32;
    let lastPixels = new Uint8Array(w * h * 4);
    const mockView = {
      resize() {},
      setTransform() {},
      uploadAndDraw(px: Uint8Array | ImageBitmap) {
        if (px instanceof Uint8Array) {
          lastPixels = new Uint8Array(px);
        }
        return { uploadMs: 0.5, drawMs: 0.2 };
      },
      drawCurrent() {},
      readPixelsTopDown() {
        return lastPixels;
      },
      destroy() {},
    } as unknown as WebGl2PreviewView;

    const output = await runBenchmark(
      {
        mode: "C3",
        scenario: "S1",
        width: w,
        height: h,
        machine: "M-B",
        gpuLoadMs: 8,
        inputs: 10,
        rateHz: 0,
        validationMode: true,
        pixelExactCheck: true,
        sessionId: "spike-test",
        dispatchInput: (gen, isFinal) => {
          const pixels = renderReferencePatternCpu(w, h, gen, DEFAULT_BARCODE_CONFIG);
          const header = encodeFrameHeader({
            magic: FRAME_HEADER_MAGIC,
            width: w,
            height: h,
            stride: w * 4,
            format: 1,
            isFinal,
            hasDirty: false,
            gen,
            paramsVersion: gen,
          });
          const packet = new Uint8Array(FRAME_HEADER_SIZE + pixels.byteLength);
          packet.set(header, 0);
          packet.set(pixels, FRAME_HEADER_SIZE);
          emitChunk?.(packet);
        },
      },
      source,
      mockView,
    );

    expect(output.schemaValidation.valid).toBe(true);
    expect(output.result.mode).toBe("C3");
    expect(output.result.scenario).toBe("S1");
    expect(output.result.inputs).toBe(10);
    expect(output.result.validation?.frames).toBe(10);
    expect(output.result.validation?.bad_frames).toBe(0);
    expect(output.result.validation?.torn).toBe(0);
    expect(output.result.validation?.time_travel).toBe(0);
  });
});
