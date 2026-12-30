import { Channel } from "@tauri-apps/api/core";
import { unpackRawFrame, type FrameMeta, type FrameSource } from "../../canvas/frames";
import { commands, events, type DevPreviewFrame_Serialize, type IpcError_Serialize, type OpenImageResp_Serialize } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";

export type OpenedImage = OpenImageResp_Serialize & { source: FrameSource; close(): Promise<void> };

type Frame = { meta: FrameMeta; px: Uint8Array };

/** Subscribe before invoking open: its worker may publish a frame or fail before the reply. */
export async function openImage(imageId: string, onFailure: (error: IpcError_Serialize) => void): Promise<OpenedImage> {
  const pending = new Map<string, DevPreviewFrame_Serialize>();
  const failures = new Map<string, IpcError_Serialize>();
  const latest = new Map<string, Frame>();
  const stops: (() => void)[] = [];
  let sessionId: string | undefined;
  let bytes: ArrayBuffer | undefined;
  let receive: Parameters<FrameSource["start"]>[0] | undefined;
  let closed = false;

  function deliver() {
    if (closed || !sessionId || !bytes) return;
    const event = pending.get(sessionId);
    if (!event) return;
    const px = unpackRawFrame(bytes, event);
    const variant = event.variant ?? "after";
    bytes = undefined;
    pending.delete(sessionId);
    try {
      if (!px || event.gen <= (latest.get(variant)?.meta.gen ?? -1)) return;
      const meta = { ...event, roi: event.roi ?? undefined };
      latest.set(variant, { meta, px });
      receive?.(meta, px);
    } finally {
      // The backend holds one frame in flight until its session/generation is acknowledged.
      void events.devPreviewFrameConsumed.emit({ sessionId, gen: event.gen }).catch(console.warn);
    }
  }

  function stop() {
    closed = true;
    for (const off of stops) off();
    stops.length = 0;
    pending.clear();
    failures.clear();
    latest.clear();
    receive = undefined;
    bytes = undefined;
  }

  try {
    stops.push(await events.devPreviewFrame.listen(({ payload }) => {
      if (closed || (sessionId && payload.sessionId !== sessionId)) return;
      pending.set(payload.sessionId, payload);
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
