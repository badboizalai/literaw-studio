/**
 * Mode C FrameSource over `literaw://frame/{session}/{gen}`: event → fetch → decode → callback.
 * One fetch in flight; while it runs only the newest event is kept (no stale or reordered frames).
 */

import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { decodeQoi } from "./qoiDecode";
import type { FrameCallback, FrameMeta, FrameSource } from "./types";

export interface UrlFrameEvent {
  sessionId: string;
  gen: number;
  paramsVersion: number;
  w: number;
  h: number;
  level: number;
  final: boolean;
  url: string;
}

export interface UrlTransport {
  subscribe(onEvent: (ev: UrlFrameEvent) => void): Promise<() => void>;
  fetchBytes(url: string): Promise<ArrayBuffer>;
}

export function createTauriUrlTransport(): UrlTransport {
  return {
    subscribe: (onEvent) =>
      listen<UrlFrameEvent>("dev://preview-frame", (e) => onEvent(e.payload)),
    async fetchBytes(url) {
      // WebView2 serves custom schemes as `http://literaw.localhost/`.
      const res = await fetch(url.replace("literaw://", convertFileSrc("", "literaw")), {
        cache: "no-store",
      });
      if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
      return res.arrayBuffer();
    },
  };
}

export abstract class ProtocolFrameSource implements FrameSource {
  abstract readonly kind: "protocol-qoi" | "protocol-jpeg";
  private unlisten: (() => void) | null = null;
  private cb: FrameCallback | null = null;
  private pending: UrlFrameEvent | null = null;
  private busy = false;
  private lastGen = 0;

  private readonly sessionId: string;
  private readonly transport: UrlTransport;

  constructor(sessionId = "spike-0", transport: UrlTransport = createTauriUrlTransport()) {
    this.sessionId = sessionId;
    this.transport = transport;
  }

  /** Decodes the payload; `release` runs after the callback returns. */
  protected abstract decode(
    bytes: ArrayBuffer,
  ): Promise<{ px: Uint8Array | ImageBitmap; release?: () => void }>;

  async start(cb: FrameCallback): Promise<void> {
    this.stop();
    this.cb = cb;
    this.lastGen = 0;
    this.unlisten = await this.transport.subscribe((ev) => {
      if (ev.sessionId !== this.sessionId) return;
      this.pending = ev;
      void this.drain();
    });
  }

  stop(): void {
    this.cb = null;
    this.pending = null;
    this.unlisten?.();
    this.unlisten = null;
  }

  private async drain(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    while (this.pending && this.cb) {
      const ev = this.pending;
      this.pending = null;
      if (ev.gen <= this.lastGen) continue;
      const cb = this.cb;
      try {
        const bytes = await this.transport.fetchBytes(ev.url);
        const tReceive = performance.now();
        const { px, release } = await this.decode(bytes);
        const meta: FrameMeta = {
          sessionId: ev.sessionId,
          gen: ev.gen,
          paramsVersion: ev.paramsVersion,
          w: ev.w,
          h: ev.h,
          stride: ev.w * 4,
          level: ev.level,
          final: ev.final,
          bytesReceived: bytes.byteLength,
          tReceive,
          decodeMs: performance.now() - tReceive,
        };
        // Stopped or restarted while awaiting: drop the frame.
        if (this.cb === cb) {
          this.lastGen = ev.gen;
          cb(meta, px);
        }
        release?.();
      } catch (err) {
        // An evicted (404) or corrupt frame is skipped; the next event replaces it.
        console.warn("frame skipped", err);
      }
    }
    this.busy = false;
  }
}

export class QoiFrameSource extends ProtocolFrameSource {
  readonly kind = "protocol-qoi" as const;

  protected async decode(bytes: ArrayBuffer) {
    return { px: decodeQoi(new Uint8Array(bytes)).data };
  }
}
