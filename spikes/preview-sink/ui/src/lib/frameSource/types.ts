/**
 * Draft `FrameSource` contract (`contracts/preview-sink.md` §4).
 */

export interface DirtyRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface FrameMeta {
  sessionId: string;
  gen: number;
  paramsVersion: number;
  w: number;
  h: number;
  stride: number;
  level: number;
  final: boolean;
  dirty?: DirtyRect;
  /** Byte length of the received transport payload (for bytes_per_frame metric). */
  bytesReceived?: number;
  /** High-resolution timestamp (`performance.now()`) when JS received the frame. */
  tReceive?: number;
  /** Decode duration in ms (0 for raw/SharedBuffer). */
  decodeMs?: number;
}

export type FrameCallback = (meta: FrameMeta, px: Uint8Array | ImageBitmap) => void;

export interface FrameSource {
  readonly kind: "sharedbuffer" | "protocol-qoi" | "protocol-jpeg" | "channel-raw";
  /**
   * Starts receiving frames and invokes `cb` with RGBA8 pixel view (`Uint8Array`, do NOT retain
   * after `cb` returns) or `ImageBitmap` (JPEG).
   */
  start(cb: FrameCallback): Promise<void>;
  stop(): void;
}
