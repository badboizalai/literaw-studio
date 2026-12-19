/**
 * Deterministic `gen` barcode decoder, CPU reference pattern generator, and 256x256 FNV-1a
 * checksum matching `spikes/preview-sink/src-tauri/src/barcode.rs` bit-for-bit.
 */

export interface BarcodeConfig {
  x: number;
  y: number;
  cellPx: number;
  bits: number;
}

export const DEFAULT_BARCODE_CONFIG: BarcodeConfig = {
  x: 0,
  y: 0,
  cellPx: 8,
  bits: 32,
};

function decodeBarcodeAt(
  buf: Uint8Array,
  width: number,
  height: number,
  stride: number,
  originX: number,
  originY: number,
  cfg: BarcodeConfig,
): number {
  if (cfg.cellPx <= 0 || cfg.bits <= 0 || cfg.bits > 32) {
    throw new Error(`Invalid barcode config: cellPx=${cfg.cellPx}, bits=${cfg.bits}`);
  }
  const reqW = originX + cfg.bits * cfg.cellPx;
  const reqH = originY + cfg.cellPx;
  if (reqW > width || reqH > height) {
    throw new Error(`Barcode region (${reqW}x${reqH}) exceeds frame (${width}x${height})`);
  }
  const need = stride * height;
  if (stride < width * 4 || buf.byteLength < need) {
    throw new Error(`Buffer too small: len=${buf.byteLength}, need=${need}`);
  }

  const cellPixels = cfg.cellPx * cfg.cellPx;
  const threshold = cellPixels * 128 * 3;
  let result = 0;

  for (let bitIdx = 0; bitIdx < cfg.bits; bitIdx++) {
    const cellX0 = originX + bitIdx * cfg.cellPx;
    let rgbSum = 0;
    for (let dy = 0; dy < cfg.cellPx; dy++) {
      const rowOffset = (originY + dy) * stride;
      for (let dx = 0; dx < cfg.cellPx; dx++) {
        const pxOffset = rowOffset + (cellX0 + dx) * 4;
        rgbSum += buf[pxOffset] + buf[pxOffset + 1] + buf[pxOffset + 2];
      }
    }
    if (rgbSum >= threshold) {
      result = (result | (1 << bitIdx)) >>> 0;
    }
  }
  return result >>> 0;
}

export function decodeBarcodeRgba(
  buf: Uint8Array,
  width: number,
  height: number,
  stride: number,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
): number {
  return decodeBarcodeAt(buf, width, height, stride, cfg.x, cfg.y, cfg);
}

export function decodeBarcodeBottomRgba(
  buf: Uint8Array,
  width: number,
  height: number,
  stride: number,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
): number {
  if (height < cfg.cellPx) {
    throw new Error(`Frame height ${height} too small for bottom barcode (${cfg.cellPx})`);
  }
  return decodeBarcodeAt(buf, width, height, stride, cfg.x, height - cfg.cellPx, cfg);
}

/**
 * Matches `barcode.rs::pattern_pixel` and `shaders/pattern.wgsl` bit-for-bit.
 */
export function patternPixel(
  x: number,
  y: number,
  width: number,
  height: number,
  frameGen: number,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
): [number, number, number, number] {
  const cell = Math.max(1, cfg.cellPx);
  const bxEnd = cfg.x + cfg.bits * cell;
  const inTop = x >= cfg.x && x < bxEnd && y >= cfg.y && y < cfg.y + cell;
  const hasBottom = height >= cell * 2;
  const inBottom = hasBottom && x >= cfg.x && x < bxEnd && y >= height - cell && y < height;

  if (inTop || inBottom) {
    const bitIdx = Math.floor((x - cfg.x) / cell);
    const bit = ((frameGen >>> (bitIdx & 31)) & 1) >>> 0;
    const v = bit !== 0 ? 255 : 0;
    return [v, v, v, 255];
  }

  if (((x + (frameGen & 63)) >>> 0) % 64 === 0 || y % 64 === 0) {
    return [224, 224, 224, 255];
  }

  const wSafe = Math.max(1, width);
  const hSafe = Math.max(1, height);
  const red = (Math.floor(((x * 255) >>> 0) / wSafe) + Math.imul(frameGen, 3)) & 255;
  const green = (Math.floor(((y * 255) >>> 0) / hSafe) + Math.imul(frameGen, 5)) & 255;
  const blue = ((x ^ y) + Math.imul(frameGen, 7)) & 255;
  return [red, green, blue, 255];
}

export function renderReferencePatternCpu(
  width: number,
  height: number,
  frameGen: number,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
): Uint8Array {
  const out = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const rowStart = y * width * 4;
    for (let x = 0; x < width; x++) {
      const [r, g, b, a] = patternPixel(x, y, width, height, frameGen, cfg);
      const off = rowStart + x * 4;
      out[off] = r;
      out[off + 1] = g;
      out[off + 2] = b;
      out[off + 3] = a;
    }
  }
  return out;
}

const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x0100000001b3n;
const MASK_64 = 0xffffffffffffffffn;

/**
 * 64-bit FNV-1a checksum over the top-left `(regionW x regionH)` RGBA8 pixels,
 * matching `barcode.rs::checksum_region_fnv1a`.
 */
export function checksumRegionFnv1a(
  buf: Uint8Array,
  stride: number,
  regionW: number,
  regionH: number,
): bigint {
  let hash = FNV_OFFSET;
  const rowBytes = regionW * 4;
  for (let y = 0; y < regionH; y++) {
    const start = y * stride;
    const end = start + rowBytes;
    if (end <= buf.byteLength) {
      for (let i = start; i < end; i++) {
        hash ^= BigInt(buf[i]);
        hash = (hash * FNV_PRIME) & MASK_64;
      }
    }
  }
  return hash;
}

/**
 * Computes the expected 64-bit FNV-1a checksum of the `(regionW x regionH)` top-left region
 * directly from `patternPixel` without allocating a full-resolution reference buffer.
 */
export function referenceRegionChecksumFnv1a(
  width: number,
  height: number,
  frameGen: number,
  regionW = 256,
  regionH = 256,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
): bigint {
  const rw = Math.min(regionW, width);
  const rh = Math.min(regionH, height);
  let hash = FNV_OFFSET;
  for (let y = 0; y < rh; y++) {
    for (let x = 0; x < rw; x++) {
      const [r, g, b, a] = patternPixel(x, y, width, height, frameGen, cfg);
      hash = ((hash ^ BigInt(r)) * FNV_PRIME) & MASK_64;
      hash = ((hash ^ BigInt(g)) * FNV_PRIME) & MASK_64;
      hash = ((hash ^ BigInt(b)) * FNV_PRIME) & MASK_64;
      hash = ((hash ^ BigInt(a)) * FNV_PRIME) & MASK_64;
    }
  }
  return hash;
}

export interface FrameValidationResult {
  topGen: number | null;
  bottomGen: number | null;
  torn: boolean;
  timeTravel: boolean;
  checksumMatch: boolean;
  badFrame: boolean;
}

export function validateFramePixels(
  buf: Uint8Array,
  width: number,
  height: number,
  stride: number,
  expectedGen: number,
  prevGen: number,
  checkPixelExact: boolean,
  cfg: BarcodeConfig = DEFAULT_BARCODE_CONFIG,
  checksumW = 256,
  checksumH = 256,
): FrameValidationResult {
  let topGen: number | null = null;
  let bottomGen: number | null = null;
  try {
    topGen = decodeBarcodeRgba(buf, width, height, stride, cfg);
    bottomGen = decodeBarcodeBottomRgba(buf, width, height, stride, cfg);
  } catch {
    return {
      topGen,
      bottomGen,
      torn: false,
      timeTravel: false,
      checksumMatch: false,
      badFrame: true,
    };
  }

  const torn = topGen !== bottomGen;
  const timeTravel = topGen < prevGen;
  const genMatch = topGen === expectedGen;

  let checksumMatch = true;
  if (checkPixelExact) {
    const rw = Math.min(checksumW, width);
    const rh = Math.min(checksumH, height);
    const actual = checksumRegionFnv1a(buf, stride, rw, rh);
    const expected = referenceRegionChecksumFnv1a(width, height, expectedGen, rw, rh, cfg);
    checksumMatch = actual === expected;
  }

  const badFrame = !genMatch || torn || timeTravel || (checkPixelExact && !checksumMatch);
  return { topGen, bottomGen, torn, timeTravel, checksumMatch, badFrame };
}
