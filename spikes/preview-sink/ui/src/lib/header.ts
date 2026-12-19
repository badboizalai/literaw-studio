/**
 * 32-byte little-endian `LRPF` binary frame header (`contracts/preview-sink.md` §2).
 * Shared by Mode B SharedBuffer and Mode C3 raw Tauri Channel payloads.
 */

export const FRAME_HEADER_MAGIC = 0x4c525046; // "LRPF"
export const FRAME_HEADER_SIZE = 32;

export const HEADER_FLAG_FINAL = 1 << 0;
export const HEADER_FLAG_DIRTY = 1 << 1;

export type PixelFormat = 1 | 2; // 1 = RGBA8 sRGB, 2 = RGBA16F (reserved)

export interface FrameHeader {
  magic: number;
  width: number;
  height: number;
  stride: number;
  format: PixelFormat;
  isFinal: boolean;
  hasDirty: boolean;
  gen: number;
  paramsVersion: number;
}

export function encodeFrameHeader(header: FrameHeader): Uint8Array {
  const buf = new ArrayBuffer(FRAME_HEADER_SIZE);
  const view = new DataView(buf);
  let flags = 0;
  if (header.isFinal) flags |= HEADER_FLAG_FINAL;
  if (header.hasDirty) flags |= HEADER_FLAG_DIRTY;

  view.setUint32(0, header.magic >>> 0, true);
  view.setUint32(4, header.width >>> 0, true);
  view.setUint32(8, header.height >>> 0, true);
  view.setUint32(12, header.stride >>> 0, true);
  view.setUint16(16, header.format, true);
  view.setUint16(18, flags, true);
  view.setUint32(20, header.gen >>> 0, true);
  view.setBigUint64(24, BigInt(header.paramsVersion), true);

  return new Uint8Array(buf);
}

export function decodeFrameHeader(bytes: Uint8Array): FrameHeader {
  if (bytes.byteLength < FRAME_HEADER_SIZE) {
    throw new Error(`Frame header too short: got ${bytes.byteLength} bytes, need ${FRAME_HEADER_SIZE}`);
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, FRAME_HEADER_SIZE);
  const magic = view.getUint32(0, true);
  if (magic !== FRAME_HEADER_MAGIC) {
    throw new Error(`Invalid frame header magic: 0x${magic.toString(16).padStart(8, "0")}`);
  }
  const format = view.getUint16(16, true);
  if (format !== 1 && format !== 2) {
    throw new Error(`Invalid pixel format: ${format}`);
  }
  const flags = view.getUint16(18, true);
  return {
    magic,
    width: view.getUint32(4, true),
    height: view.getUint32(8, true),
    stride: view.getUint32(12, true),
    format,
    isFinal: (flags & HEADER_FLAG_FINAL) !== 0,
    hasDirty: (flags & HEADER_FLAG_DIRTY) !== 0,
    gen: view.getUint32(20, true),
    paramsVersion: Number(view.getBigUint64(24, true)),
  };
}
