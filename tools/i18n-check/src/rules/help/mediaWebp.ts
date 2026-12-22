// WebP container header reader (RIFF/VP8/VP8L/VP8X/ANIM/ANMF), no native library.

export interface WebpInfo {
  width: number;
  height: number;
  animated: boolean;
  frames: number;
  durationMs: number;
  /** 0 = forever; 1 for still images */
  loopCount: number;
}

/** null when `data` is not a complete WebP file. */
export function readWebp(data: Uint8Array): WebpInfo | null {
  const b = Buffer.from(data.buffer, data.byteOffset, data.byteLength);
  if (b.length < 12 || b.toString("latin1", 0, 4) !== "RIFF" || b.toString("latin1", 8, 12) !== "WEBP") return null;
  const end = 8 + b.readUInt32LE(4);
  if (end > b.length) return null;
  let size: [number, number] | undefined;
  let frames = 0;
  let durationMs = 0;
  let loop: number | undefined;
  for (let at = 12; at + 8 <= end; ) {
    const id = b.toString("latin1", at, at + 4);
    const len = b.readUInt32LE(at + 4);
    const p = at + 8;
    if (p + len > end) return null;
    if (id === "VP8X" && len >= 10) size = [b.readUIntLE(p + 4, 3) + 1, b.readUIntLE(p + 7, 3) + 1];
    else if (id === "VP8 " && len >= 10 && b.readUIntBE(p + 3, 3) === 0x9d012a) {
      size ??= [b.readUInt16LE(p + 6) & 0x3fff, b.readUInt16LE(p + 8) & 0x3fff];
    } else if (id === "VP8L" && len >= 5 && b[p] === 0x2f) {
      const bits = b.readUInt32LE(p + 1);
      size ??= [(bits & 0x3fff) + 1, ((bits >>> 14) & 0x3fff) + 1];
    } else if (id === "ANIM" && len >= 6) loop = b.readUInt16LE(p + 4);
    else if (id === "ANMF" && len >= 16) {
      frames++;
      durationMs += b.readUIntLE(p + 12, 3);
    }
    at = p + len + (len & 1);
  }
  if (!size) return null;
  const animated = loop !== undefined && frames > 0;
  return {
    width: size[0],
    height: size[1],
    animated,
    frames: animated ? frames : 1,
    durationMs: animated ? durationMs : 0,
    loopCount: animated ? loop! : 1,
  };
}
