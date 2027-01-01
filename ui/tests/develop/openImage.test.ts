import { beforeEach, expect, it, vi } from "vitest";
import type { DevPreviewFrame_Serialize, IpcError_Serialize } from "../../src/lib/ipc/bindings";
import { openImage } from "../../src/lib/develop/canvas/openImage";

const ipc = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  listenFrame: vi.fn(),
  listenFailure: vi.fn(),
  consumed: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {
    constructor(readonly onmessage: (buffer: ArrayBuffer) => void) {}
  },
}));
vi.mock("../../src/lib/ipc/bindings", () => ({
  commands: { devOpenImage: ipc.open, devCloseImage: ipc.close, devFrameConsumed: ipc.consumed },
  events: {
    devPreviewFrame: { listen: ipc.listenFrame },
    devOpenFailed: { listen: ipc.listenFailure },
  },
}));

const frame = (sessionId: string, gen: number, version = 0): DevPreviewFrame_Serialize => ({
  sessionId, gen, version, w: 2, h: 2, level: 2, final: true, slot: null, variant: "after",
});
function packet(gen: number, version = 0, stride = 12) {
  const bytes = new ArrayBuffer(32 + stride * 2);
  const header = new DataView(bytes);
  [0x4c525046, 2, 2, stride].forEach((n, i) => header.setUint32(i * 4, n, true));
  header.setUint16(16, 1, true);
  header.setUint16(18, 1, true);
  header.setUint32(20, gen, true);
  header.setBigUint64(24, BigInt(version), true);
  const px = new Uint8Array(bytes, 32);
  px.fill(42, 0, 8);
  px.fill(99, stride, stride + 8);
  return bytes;
}

let notifyFrame: (e: { payload: DevPreviewFrame_Serialize }) => void;
let notifyFailure: (e: { payload: { sessionId: string; error: IpcError_Serialize } }) => void;
const stopFrame = vi.fn();
const stopFailure = vi.fn();
const ok = (sessionId: string) => ({ status: "ok", data: { sessionId } });

beforeEach(() => {
  vi.resetAllMocks();
  ipc.listenFrame.mockImplementation(async (cb) => { notifyFrame = cb; return stopFrame; });
  ipc.listenFailure.mockImplementation(async (cb) => { notifyFailure = cb; return stopFailure; });
  ipc.close.mockResolvedValue({ status: "ok", data: null });
  ipc.consumed.mockResolvedValue({ status: "ok", data: null });
});

// TC-UNIT-VIEW-016
it("joins early ChannelRaw bytes with the current session's metadata, strips stride and acknowledges", async () => {
  let send: (bytes: ArrayBuffer) => void = () => {};
  ipc.open.mockImplementation(async (_, channel) => {
    send = channel.onmessage;
    notifyFrame({ payload: frame("old", 1) });
    send(packet(1));
    notifyFrame({ payload: frame("current", 1) });
    return ok("current");
  });
  const image = await openImage("raw", vi.fn());
  const render = vi.fn();
  await image.source.start(render);
  expect(render).toHaveBeenCalledWith(frame("current", 1), new Uint8Array([
    42, 42, 42, 42, 42, 42, 42, 42, 99, 99, 99, 99, 99, 99, 99, 99,
  ]));
  notifyFrame({ payload: frame("current", 2, 3) });
  expect(render).toHaveBeenCalledTimes(1);
  send(packet(2, 3, 8));
  expect(render).toHaveBeenLastCalledWith(frame("current", 2, 3), expect.any(Uint8Array));
  expect(ipc.consumed.mock.calls).toEqual([["current", 1], ["current", 2]]);
  await image.close();
});

// TC-UNIT-VIEW-017
it("drops stale and malformed frames, and stops accepting frames once the image closes", async () => {
  ipc.open.mockResolvedValue(ok("current"));
  const image = await openImage("raw", vi.fn());
  const send = ipc.open.mock.calls[0][1].onmessage;
  const deliver = (gen: number, bytes: ArrayBuffer) => {
    send(bytes);
    notifyFrame({ payload: frame("current", gen) });
  };
  const render = vi.fn();
  await image.source.start(render);
  deliver(3, packet(3));
  deliver(2, packet(2));
  deliver(4, new ArrayBuffer(0));
  deliver(5, packet(5, 3)); // mismatched version
  expect(render).toHaveBeenCalledTimes(1);
  expect(ipc.consumed.mock.calls).toEqual([["current", 3], ["current", 2], ["current", 4], ["current", 5]]);

  await image.close();
  deliver(6, packet(6));
  expect(render).toHaveBeenCalledTimes(1);
  expect(ipc.consumed).toHaveBeenCalledTimes(4);
  expect(ipc.close).toHaveBeenCalledWith("current");
  expect(stopFrame).toHaveBeenCalledOnce();
  expect(stopFailure).toHaveBeenCalledOnce();
});

// TC-UNIT-VIEW-018
it("reports a background decode failure that beats the open reply, scoped to its session", async () => {
  const error: IpcError_Serialize = {
    code: "E_DECODE_CORRUPT", messageKey: "common.error.decode_corrupt", severity: "error", recoverable: true,
  };
  ipc.open.mockImplementation(async () => {
    notifyFailure({ payload: { sessionId: "old", error } });
    notifyFailure({ payload: { sessionId: "current", error } });
    return ok("current");
  });
  const fail = vi.fn();
  const image = await openImage("broken", fail);
  expect(fail).toHaveBeenCalledExactlyOnceWith(error);
  notifyFailure({ payload: { sessionId: "old", error } });
  expect(fail).toHaveBeenCalledTimes(1);
  await image.close();
});

// TC-INT-PYR-010: Mode B SharedBuffer slots (larger than the frame payload) deliver pixels and ack.
it("reads frames from WebView2 SharedBuffer slots when event.slot is set", async () => {
  const webview = new EventTarget();
  const prevChrome = (globalThis as { chrome?: unknown }).chrome;
  (globalThis as { chrome?: unknown }).chrome = { webview };
  try {
    ipc.open.mockResolvedValue(ok("sb-session"));
    const image = await openImage("raw", vi.fn());
    const render = vi.fn();
    await image.source.start(render);

    const slotBuf = new ArrayBuffer(1024);
    new Uint8Array(slotBuf).set(new Uint8Array(packet(1, 0, 8)));
    const ev = Object.assign(new Event("sharedbufferreceived"), {
      additionalData: { slot: 0 },
      getBuffer: () => slotBuf,
    });
    webview.dispatchEvent(ev);
    notifyFrame({ payload: { ...frame("sb-session", 1, 0), slot: 0 } });

    expect(render).toHaveBeenCalledWith(
      { ...frame("sb-session", 1, 0), slot: 0 },
      new Uint8Array([42, 42, 42, 42, 42, 42, 42, 42, 99, 99, 99, 99, 99, 99, 99, 99]),
    );
    expect(ipc.consumed).toHaveBeenCalledWith("sb-session", 1);
    await image.close();
  } finally {
    if (prevChrome === undefined) delete (globalThis as { chrome?: unknown }).chrome;
    else (globalThis as { chrome?: unknown }).chrome = prevChrome;
  }
});
