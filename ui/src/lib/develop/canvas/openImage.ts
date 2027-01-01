import { Channel } from "@tauri-apps/api/core";
import { unpackRawFrame, type FrameMeta, type FrameSource } from "../../canvas/frames";
import { commands, events, type DevPreviewFrame_Serialize, type IpcError_Serialize, type OpenImageResp_Serialize } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";

export type OpenedImage = OpenImageResp_Serialize & { source: FrameSource; close(): Promise<void> };

type Frame = { meta: FrameMeta; px: Uint8Array };
type SharedBufferEvent = Event & { additionalData?: { slot?: number }; getBuffer(): ArrayBuffer };

const sharedSlots = new Map<number, ArrayBuffer>();
const sharedWaiters = new Set<() => void>();
let sharedTarget: EventTarget | undefined;

function ensureSharedBuffers() {
  const webview = (globalThis as { chrome?: { webview?: EventTarget } }).chrome?.webview;
  if (!webview?.addEventListener || webview === sharedTarget) return;
  sharedTarget = webview;
  sharedSlots.clear();
  webview.addEventListener("sharedbufferreceived", (ev) => {
    const e = ev as SharedBufferEvent;
    const slot = e.additionalData?.slot;
    if (typeof slot === "number") {
      sharedSlots.set(slot, e.getBuffer());
      for (const wake of sharedWaiters) wake();
    }
  });
}

/** Subscribe before invoking open: its worker may publish a frame or fail before the reply. */
export async function openImage(imageId: string, onFailure: (error: IpcError_Serialize) => void): Promise<OpenedImage> {
  ensureSharedBuffers();
  const pending = new Map<string, DevPreviewFrame_Serialize[]>();
  const failures = new Map<string, IpcError_Serialize>();
  const latest = new Map<string, Frame>();
  const stops: (() => void)[] = [];
  let sessionId: string | undefined;
  let bytes: ArrayBuffer | undefined;
  let receive: Parameters<FrameSource["start"]>[0] | undefined;
  let closed = false;

  function deliver() {
    if (closed || !sessionId) return;
    const queue = pending.get(sessionId);
    if (!queue?.length) return;
    while (queue.length > 0) {
      const event = queue[0];
      const buf = event.slot != null ? sharedSlots.get(event.slot) : bytes;
      if (!buf) return;
      queue.shift();
      const px = unpackRawFrame(buf, event);
      const variant = event.variant ?? "after";
      if (event.slot == null) bytes = undefined;
      try {
        if (!px || event.gen <= (latest.get(variant)?.meta.gen ?? -1)) continue;
        const meta = { ...event, roi: event.roi ?? undefined };
        // Copy out of a SharedBuffer slot before acknowledging so Rust may reuse it safely.
        const copy = event.slot != null ? new Uint8Array(px) : px;
        latest.set(variant, { meta, px: copy });
        receive?.(meta, copy);
      } finally {
        // The backend holds the frame/slot in flight until its session/generation is acknowledged.
        void unwrap(commands.devFrameConsumed(sessionId, event.gen)).catch(console.warn);
      }
    }
    pending.delete(sessionId);
  }

  function stop() {
    closed = true;
    sharedWaiters.delete(deliver);
    for (const off of stops) off();
    stops.length = 0;
    pending.clear();
    failures.clear();
    latest.clear();
    receive = undefined;
    bytes = undefined;
  }

  try {
    sharedWaiters.add(deliver);
    stops.push(await events.devPreviewFrame.listen(({ payload }) => {
      if (closed || (sessionId && payload.sessionId !== sessionId)) return;
      const list = pending.get(payload.sessionId) ?? [];
      list.push(payload);
      pending.set(payload.sessionId, list);
      deliver();
    }));
    stops.push(await events.devOpenFailed.listen(({ payload }) => {
      if (closed) return;
      if (!sessionId) failures.set(payload.sessionId, payload.error);
      else if (payload.sessionId === sessionId) onFailure(payload.error);
    }));
    const channel = new Channel<ArrayBuffer>((message) => {
      if (closed) return;
      bytes = message;
      deliver();
    });
    const opened = await unwrap(commands.devOpenImage(imageId, channel));
    sessionId = opened.sessionId;
    for (const id of pending.keys()) if (id !== sessionId) pending.delete(id);
    const failure = failures.get(sessionId);
    failures.clear();
    if (failure) onFailure(failure);
    deliver();

    return {
      ...opened,
      source: {
        async start(cb) {
          if (closed) return;
          receive = cb;
          for (const { meta, px } of latest.values()) cb(meta, px);
        },
        stop() { receive = undefined; },
      },
      async close() {
        if (closed) return;
        stop();
        await unwrap(commands.devCloseImage(opened.sessionId));
      },
    };
  } catch (error) {
    stop();
    throw error;
  }
}
