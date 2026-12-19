/**
 * Mode B (`sharedbuffer`) FrameSource: WebView2 SharedBuffer ring (3 slots, posted once by Rust)
 * + small `dev://preview-frame` events `{slot, gen, w, h, ...}` (`contracts/preview-sink.md` §3).
 * Slot ownership: Ready (event) → InUse (callback uploads) → released back to Rust right after.
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { FRAME_HEADER_SIZE, decodeFrameHeader } from "../header";
import type { DirtyRect, FrameCallback, FrameMeta, FrameSource } from "./types";

export interface SlotEvent {
  sessionId: string;
  gen: number;
  paramsVersion: number;
  slot: number;
  w: number;
  h: number;
  level: number;
  final: boolean;
  dirty?: DirtyRect;
}

export interface SharedBufferTransport {
  /** Called once per slot when Rust posts its SharedBuffer. */
  onBuffer(cb: (slot: number, buf: ArrayBuffer) => void): () => void;
  onFrame(cb: (ev: SlotEvent) => void): Promise<() => void>;
  release(slot: number): void;
}

interface WebView2SharedBufferEvent extends Event {
  additionalData: { slot: number };
  getBuffer(): ArrayBuffer;
}

interface WebView2 {
  addEventListener(type: "sharedbufferreceived", cb: (e: WebView2SharedBufferEvent) => void): void;
  removeEventListener(type: "sharedbufferreceived", cb: (e: WebView2SharedBufferEvent) => void): void;
}

function webview2(): WebView2 | undefined {
  return (globalThis as { chrome?: { webview?: WebView2 } }).chrome?.webview;
}

/** `false` outside WebView2 (WebKitGTK/WSLg) → use Mode C (REQ-F02-06). */
export function sharedBufferSupported(): boolean {
  return webview2() !== undefined;
}

export function createWebView2Transport(sessionId: string): SharedBufferTransport {
  return {
    onBuffer(cb) {
      const wv = webview2();
      if (!wv) throw new Error("chrome.webview unavailable");
      const handler = (e: WebView2SharedBufferEvent) => cb(e.additionalData.slot, e.getBuffer());
      wv.addEventListener("sharedbufferreceived", handler);
      return () => wv.removeEventListener("sharedbufferreceived", handler);
    },
    onFrame(cb) {
      return listen<SlotEvent>("dev://preview-frame", (e) => cb(e.payload));
    },
    release(slot) {
      void invoke("preview_release_slot", { sessionId, slot }).catch(() => {});
    },
  };
}

export class SharedBufferFrameSource implements FrameSource {
  readonly kind = "sharedbuffer" as const;
  private readonly sessionId: string;
  private readonly transport: SharedBufferTransport;
  private readonly slots: ArrayBuffer[] = [];
  private cleanups: Array<() => void> = [];
  private active = false;
  private lastGen = -1;

  constructor(sessionId = "spike-0", transport?: SharedBufferTransport) {
    this.sessionId = sessionId;
    this.transport = transport ?? createWebView2Transport(sessionId);
  }

  async start(cb: FrameCallback): Promise<void> {
    this.stop();
    this.active = true;
    this.lastGen = -1;
    this.cleanups.push(this.transport.onBuffer((slot, buf) => (this.slots[slot] = buf)));
    this.cleanups.push(await this.transport.onFrame((ev) => this.onFrame(ev, cb)));
  }

  private onFrame(ev: SlotEvent, cb: FrameCallback): void {
    if (!this.active) return;
    const tReceive = performance.now();
    try {
      const buf = this.slots[ev.slot];
      if (!buf || ev.gen <= this.lastGen) return; // unknown slot or time-travel: drop
      const header = decodeFrameHeader(new Uint8Array(buf, 0, FRAME_HEADER_SIZE));
      if (header.gen !== ev.gen) return; // slot not holding this frame: drop
      this.lastGen = ev.gen;
      const meta: FrameMeta = {
        sessionId: this.sessionId,
        gen: ev.gen,
        paramsVersion: header.paramsVersion,
        w: header.width,
        h: header.height,
        stride: header.stride,
        level: ev.level,
        final: header.isFinal,
        dirty: ev.dirty,
        bytesReceived: 0, // pixels are shared memory; only the event crosses IPC
        tReceive,
        decodeMs: 0,
      };
      // Zero-copy view into the shared slot; valid only until release below.
      cb(meta, new Uint8Array(buf, FRAME_HEADER_SIZE, header.stride * header.height));
    } finally {
      this.transport.release(ev.slot);
    }
  }

  stop(): void {
    this.active = false;
    for (const c of this.cleanups) c();
    this.cleanups = [];
  }
}
