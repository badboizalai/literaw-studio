/**
 * Mode C3 (`channel-raw`) FrameSource adapter over Tauri v2 `Channel` binary payloads.
 * Each message contains a 32-byte little-endian `LRPF` header followed by `stride * height` RGBA8 bytes.
 */

import { Channel, invoke } from "@tauri-apps/api/core";
import { FRAME_HEADER_SIZE, decodeFrameHeader } from "../header";
import type { FrameCallback, FrameMeta, FrameSource } from "./types";

export interface RawChannelTransport {
  open(onBytes: (payload: ArrayBuffer | Uint8Array) => void): Promise<() => void>;
}

/**
 * Default Tauri IPC Channel transport: subscribes via `spike_subscribe_c3` command.
 */
export function createTauriChannelTransport(sessionId: string): RawChannelTransport {
  return {
    async open(onBytes) {
      const channel = new Channel<ArrayBuffer | Uint8Array | number[]>();
      channel.onmessage = (msg) => {
        if (msg instanceof ArrayBuffer || msg instanceof Uint8Array) {
          onBytes(msg);
        } else if (Array.isArray(msg)) {
          onBytes(new Uint8Array(msg));
        }
      };
      await invoke("spike_subscribe_c3", { sessionId, channel });
      return () => {
        channel.onmessage = () => {};
        void invoke("spike_unsubscribe_c3", { sessionId }).catch(() => {});
      };
    },
  };
}

export class ChannelRawFrameSource implements FrameSource {
  readonly kind = "channel-raw" as const;
  private readonly sessionId: string;
  private readonly transport: RawChannelTransport;
  private cleanup: (() => void) | null = null;
  private active = false;

  constructor(sessionId = "spike-0", transport?: RawChannelTransport) {
    this.sessionId = sessionId;
    this.transport = transport ?? createTauriChannelTransport(sessionId);
  }

  async start(cb: FrameCallback): Promise<void> {
    this.stop();
    this.active = true;
    this.cleanup = await this.transport.open((payload) => {
      if (!this.active) return;
      const tReceive = performance.now();
      const bytes =
        payload instanceof Uint8Array ? payload : new Uint8Array(payload);
      if (bytes.byteLength < FRAME_HEADER_SIZE) return;

      const header = decodeFrameHeader(bytes);
      const pixelBytes = header.stride * header.height;
      if (bytes.byteLength < FRAME_HEADER_SIZE + pixelBytes) return;

      // Zero-copy view into the received buffer; caller must not retain after cb returns.
      const pixels = bytes.subarray(FRAME_HEADER_SIZE, FRAME_HEADER_SIZE + pixelBytes);
      const meta: FrameMeta = {
        sessionId: this.sessionId,
        gen: header.gen,
        paramsVersion: header.paramsVersion,
        w: header.width,
        h: header.height,
        stride: header.stride,
        level: 0,
        final: header.isFinal,
        bytesReceived: bytes.byteLength,
        tReceive,
        decodeMs: 0,
      };
      cb(meta, pixels);
    });
  }

  stop(): void {
    this.active = false;
    if (this.cleanup) {
      this.cleanup();
      this.cleanup = null;
    }
  }
}
