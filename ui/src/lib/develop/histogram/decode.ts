// Body of a HISTOGRAM frame (SPEC-F04 binary-frames.md §2), little-endian like every host we ship on.

export interface HistogramData {
  version: number;
  bins: 256;
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  l: Uint32Array;
}

const HEAD = 8;
const BINS = 256;

/** `frameBody` = `parseHeader(buf).body`; its offset in the buffer must be a multiple of 4. Null if damaged. */
export function decodeHistogram(frameBody: DataView): HistogramData | null {
  if (
    frameBody.byteLength !== HEAD + 4 * BINS * 4 ||
    frameBody.getUint16(4, true) !== BINS ||
    frameBody.getUint16(6, true) !== 4
  )
    return null;
  const channel = (c: number) =>
    new Uint32Array(frameBody.buffer, frameBody.byteOffset + HEAD + c * BINS * 4, BINS);
  return { version: frameBody.getUint32(0, true), bins: BINS, r: channel(0), g: channel(1), b: channel(2), l: channel(3) };
}
