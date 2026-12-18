import { afterEach, describe, expect, it, vi } from "vitest";
import { FrameKind, parseHeader } from "./frames";

// Same bytes as `WIRE` in crates/literaw-app/src/ipc/frames.rs.
const WIRE = [0x4c, 0x52, 0x41, 0x57, 1, 0, 1, 1, 7, 0, 0, 0, 3, 0, 0, 0, 0xaa, 0xbb, 0xcc];

const buf = (bytes: number[]) => new Uint8Array(bytes).buffer;
const patched = (at: number, value: number) => buf(WIRE.map((b, i) => (i === at ? value : b)));

afterEach(() => vi.restoreAllMocks());

// TC-UNIT-IPC-006
describe("parseHeader", () => {
  it("decodes the frame the Rust encoder emits", () => {
    const frame = parseHeader(buf(WIRE));
    expect(frame).toMatchObject({ kind: FrameKind.Histogram, flags: 1, seq: 7 });
    const body = frame!.body;
    expect([...new Uint8Array(body.buffer, body.byteOffset, body.byteLength)]).toEqual([0xaa, 0xbb, 0xcc]);
  });

  it.each([
    ["bad magic", patched(0, 0)],
    ["bad version", patched(4, 2)],
    ["length too large", patched(12, 4)],
    ["length too small", patched(12, 2)],
    ["truncated body", buf(WIRE.slice(0, -1))],
    ["truncated header", buf(WIRE.slice(0, 15))],
    ["empty", buf([])],
  ])("returns null and warns on %s", (_name, input) => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(parseHeader(input)).toBeNull();
    expect(warn).toHaveBeenCalledOnce();
  });
});
