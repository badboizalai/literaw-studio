// Binary frame parser (SPEC-F04 contracts/binary-frames.md). Little-endian, 16-byte header.

export const FrameKind = {
  Histogram: 1,
  ThumbBatch: 2,
  MaskPreview: 3,
  PreviewFrameC: 4,
} as const;

export interface Frame {
  kind: number;
  flags: number;
  seq: number;
  body: DataView;
}

const HEADER_LEN = 16;
const MAGIC = 0x4c524157; // "LRAW", read big-endian
const VERSION = 1;

/** Returns null (and warns) on a bad magic, version or length; never throws. */
export function parseHeader(buf: ArrayBuffer): Frame | null {
  const bodyLen = buf.byteLength - HEADER_LEN;
  if (bodyLen >= 0) {
    const v = new DataView(buf);
    if (v.getUint32(0) === MAGIC && v.getUint16(4, true) === VERSION && v.getUint32(12, true) === bodyLen) {
      return {
        kind: v.getUint8(6),
        flags: v.getUint8(7),
        seq: v.getUint32(8, true),
        body: new DataView(buf, HEADER_LEN, bodyLen),
      };
    }
  }
  console.warn(`ipc: rejected binary frame (${buf.byteLength} B)`);
  return null;
}
