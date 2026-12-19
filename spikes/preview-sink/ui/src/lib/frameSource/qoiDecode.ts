/**
 * QOI decoder written from the public specification (https://qoiformat.org/qoi-specification.pdf).
 * Always returns tightly packed RGBA8.
 */

export interface QoiImage {
  width: number;
  height: number;
  data: Uint8Array;
}

// 4096×4096: above R3, small enough that a corrupt header cannot exhaust memory.
const MAX_PIXELS = 1 << 24;

export function decodeQoi(bytes: Uint8Array): QoiImage {
  if (bytes.length < 22 || String.fromCharCode(...bytes.subarray(0, 4)) !== "qoif") {
    throw new Error("not a QOI image");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const width = view.getUint32(4);
  const height = view.getUint32(8);
  if (width === 0 || height === 0 || width * height > MAX_PIXELS) {
    throw new Error(`bad QOI size ${width}x${height}`);
  }

  const data = new Uint8Array(width * height * 4);
  const seen = new Uint8Array(64 * 4);
  const end = bytes.length - 8; // end marker
  let p = 14;
  let run = 0;
  let r = 0;
  let g = 0;
  let b = 0;
  let a = 255;

  for (let out = 0; out < data.length; out += 4) {
    if (run > 0) {
      run--;
    } else {
      if (p >= end) throw new Error("truncated QOI image");
      const op = bytes[p++];
      if (op === 0xfe || op === 0xff) {
        r = bytes[p++];
        g = bytes[p++];
        b = bytes[p++];
        if (op === 0xff) a = bytes[p++];
      } else if (op >> 6 === 0) {
        const i = op * 4;
        r = seen[i];
        g = seen[i + 1];
        b = seen[i + 2];
        a = seen[i + 3];
      } else if (op >> 6 === 1) {
        r = (r + ((op >> 4) & 3) - 2) & 255;
        g = (g + ((op >> 2) & 3) - 2) & 255;
        b = (b + (op & 3) - 2) & 255;
      } else if (op >> 6 === 2) {
        const next = bytes[p++];
        const dg = (op & 63) - 32;
        r = (r + dg - 8 + (next >> 4)) & 255;
        g = (g + dg) & 255;
        b = (b + dg - 8 + (next & 15)) & 255;
      } else {
        run = op & 63;
      }
      const i = ((r * 3 + g * 5 + b * 7 + a * 11) & 63) * 4;
      seen[i] = r;
      seen[i + 1] = g;
      seen[i + 2] = b;
      seen[i + 3] = a;
    }
    data[out] = r;
    data[out + 1] = g;
    data[out + 2] = b;
    data[out + 3] = a;
  }
  return { width, height, data };
}
