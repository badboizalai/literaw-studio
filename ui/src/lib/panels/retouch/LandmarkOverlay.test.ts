import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { commands } from "../../ipc/bindings";
import LandmarkOverlay, { decodeLandmarks } from "./LandmarkOverlay.svelte";

const faceId = "fedcba9876543210";

function frame() {
  const buffer = new ArrayBuffer(16 + 4 + 12 + 478 * 12);
  const view = new DataView(buffer);
  view.setUint32(0, 0x4c524157);
  view.setUint16(4, 1, true);
  view.setUint8(6, 5);
  view.setUint8(7, 1);
  view.setUint32(12, buffer.byteLength - 16, true);
  view.setUint16(16, 1, true);
  view.setBigUint64(20, BigInt(`0x${faceId}`), true);
  view.setUint16(28, 478, true);
  view.setFloat32(32, 0.125, true);
  view.setFloat32(36, 0.5, true);
  return buffer;
}

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

// TC-INT-FACE-005
it("decodes the full 64-bit ID and the little-endian landmark triples", () => {
  const decoded = decodeLandmarks(frame());
  expect(decoded?.get(faceId)).toHaveLength(478 * 3);
  expect(Array.from(decoded?.get(faceId)?.slice(0, 3) ?? [])).toEqual([0.125, 0.5, 0]);
  for (const [offset, value] of [[6, 4], [16, 2], [28, 477]]) {
    const bad = frame();
    new DataView(bad).setUint8(offset, value);
    expect(decodeLandmarks(bad)).toBeNull();
  }
});

// TC-E2E-FACE-001
it("projects landmarks onto the viewport, draws lines and points, and drops late frames when closed", async () => {
  mockIPC(() => {});
  const ctx = {
    setTransform: vi.fn(), clearRect: vi.fn(), beginPath: vi.fn(), closePath: vi.fn(),
    moveTo: vi.fn(), lineTo: vi.fn(), stroke: vi.fn(), fillRect: vi.fn(),
  };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((() => ctx) as never);
  let push: ((b: ArrayBuffer) => void) | undefined;
  const stream = vi.spyOn(commands, "retFaceLandmarksStream").mockImplementation(async (_id, _faces, channel) => {
    push = channel.onmessage;
    push(frame());
    return { status: "ok", data: null };
  });
  const props = {
    sessionId: "s1", faceIds: [faceId], enabled: true,
    viewport: {
      width: 800, height: 600, dpr: 2,
      toCss: (x: number, y: number): [number, number] => [20 + x * 400, 5 + y * 200],
    },
  };
  const overlay = render(LandmarkOverlay, { props });
  await waitFor(() => expect(ctx.fillRect).toHaveBeenCalledWith(68, 103, 4, 4));
  expect(ctx.setTransform).toHaveBeenCalledWith(2, 0, 0, 2, 0, 0);
  expect(ctx.lineTo).toHaveBeenCalled();
  expect(ctx.stroke).toHaveBeenCalled();
  expect(stream).toHaveBeenCalledWith("s1", [faceId], expect.anything());
  await overlay.rerender({ ...props, enabled: false });
  expect(overlay.container.querySelector("canvas")).toBeNull();
  ctx.fillRect.mockClear();
  push?.(frame());
  expect(ctx.fillRect).not.toHaveBeenCalled();
});
