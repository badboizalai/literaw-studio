// T-U05-08: HELP-MEDIA-* rules and the help-media.json builder (SPEC-U05 AC-U05-07).
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { helpMedia, helpMediaManifest, type MediaSources } from "../../../src/rules/help/media.ts";
import { readWebp } from "../../../src/rules/help/mediaWebp.ts";

const u16 = (n: number) => [n & 255, (n >> 8) & 255];
const u24 = (n: number) => [...u16(n), (n >> 16) & 255];
const u32 = (n: number) => [...u16(n), ...u16(n >>> 16)];
const ascii = (s: string) => [...Buffer.from(s, "ascii")];
const chunk = (id: string, data: number[]) => [...ascii(id), ...u32(data.length), ...data, ...(data.length & 1 ? [0] : [])];
const riff = (...chunks: number[][]) => {
  const body = [...ascii("WEBP"), ...chunks.flat()];
  return Uint8Array.from([...ascii("RIFF"), ...u32(body.length), ...body]);
};

const lossy = (w: number, h: number) => chunk("VP8 ", [0, 0, 0, 0x9d, 0x01, 0x2a, ...u16(w), ...u16(h)]);
const still = (w = 240, h = 150, pad = 0) => riff(lossy(w, h), chunk("JUNK", new Array(pad).fill(0)));
const lossless = (w: number, h: number) => riff(chunk("VP8L", [0x2f, ...u32((w - 1) | ((h - 1) << 14))]));
const animated = ({ loop = 2, frames = 2, ms = 500 } = {}) =>
  riff(
    chunk("VP8X", [0x02, 0, 0, 0, ...u24(239), ...u24(149)]),
    chunk("ANIM", [0, 0, 0, 0, ...u16(loop)]),
    ...Array.from({ length: frames }, () => chunk("ANMF", [...u24(0), ...u24(0), ...u24(239), ...u24(149), ...u24(ms), 0])),
  );

const KEY = "view.clipping.warning";
const tmp: string[] = [];
afterEach(() => tmp.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

function folder(files: Record<string, Uint8Array>) {
  const dir = mkdtempSync(join(tmpdir(), "help-media-"));
  tmp.push(dir);
  for (const [name, data] of Object.entries(files)) writeFileSync(join(dir, name), data);
  return dir;
}
const sourced = (files: Record<string, unknown>): MediaSources =>
  Object.fromEntries(Object.keys(files).map((f) => [f, { source: "test", license: "CC0-1.0" }]));
const run = (files: Record<string, Uint8Array>, sources = sourced(files)) =>
  helpMedia(folder(files), sources, new Set([KEY]));
const codes = (files: Record<string, Uint8Array>, sources?: MediaSources) => run(files, sources).map((d) => d.code);

describe("readWebp", () => {
  it("reads VP8, VP8L and animated VP8X headers", () => {
    const flat = { animated: false, frames: 1, durationMs: 0, loopCount: 1 };
    expect(readWebp(still())).toEqual({ width: 240, height: 150, ...flat });
    expect(readWebp(lossless(480, 300))).toEqual({ width: 480, height: 300, ...flat });
    expect(readWebp(animated({ frames: 3, ms: 400 }))).toEqual({
      width: 240, height: 150, animated: true, frames: 3, durationMs: 1200, loopCount: 2,
    });
  });

  it("rejects non-WebP and truncated data", () => {
    expect(readWebp(Uint8Array.from([0x89, ...ascii("PNG\r\n\x1a\n0000")]))).toBeNull();
    expect(readWebp(still().slice(0, 24))).toBeNull();
    expect(readWebp(riff(chunk("VP8X", [0, 0])))).toBeNull();
    expect(readWebp(riff())).toBeNull();
  });
});

describe("HELP-MEDIA-*", () => {
  // TC-UNIT-HELP-007
  it("accepts valid static, hi-dpi and animated media", () => {
    expect(run({ [`${KEY}.webp`]: animated(), [`${KEY}@2x.webp`]: still(480, 300), [`${KEY}.poster.webp`]: still() })).toEqual([]);
  });

  // TC-UNIT-HELP-007
  it.each([
    ["HELP-MEDIA-SIZE", `${KEY}.webp`, still(240, 150, 95 * 1024)],
    ["HELP-MEDIA-FORMAT", `${KEY}.png`, Uint8Array.from([0x89, ...ascii("PNG")])],
    ["HELP-MEDIA-DIM", `${KEY}.webp`, still(320, 200)],
    ["HELP-MEDIA-DIM", `${KEY}@2x.webp`, still()],
    ["HELP-MEDIA-ORPHAN", "view.nope.webp", still()],
  ])("%s for %s", (code, name, data) => {
    expect(codes({ [name]: data })).toEqual([code]);
  });

  // TC-UNIT-HELP-007
  it("HELP-MEDIA-LOOP: loop count, duration, poster", () => {
    const poster = { [`${KEY}.poster.webp`]: still() };
    for (const bad of [animated({ loop: 0 }), animated({ loop: 3 }), animated({ frames: 4, ms: 800 }), animated({ frames: 91, ms: 10 })]) {
      expect(codes({ [`${KEY}.webp`]: bad, ...poster })).toEqual(["HELP-MEDIA-LOOP"]);
    }
    expect(codes({ [`${KEY}.webp`]: animated() })).toEqual(["HELP-MEDIA-LOOP"]);
    expect(codes({ [`${KEY}.webp`]: animated(), [`${KEY}.poster.webp`]: animated() })).toContain("HELP-MEDIA-LOOP");
  });

  // TC-UNIT-HELP-007
  it("HELP-MEDIA-SOURCE: missing entry, empty source, other license", () => {
    const files = { [`${KEY}.webp`]: still() };
    const bad: MediaSources[] = [
      {},
      { [`${KEY}.webp`]: { source: "", license: "CC0-1.0" } },
      { [`${KEY}.webp`]: { source: "web", license: "CC-BY-4.0" } },
    ];
    for (const sources of bad) expect(codes(files, sources)).toEqual(["HELP-MEDIA-SOURCE"]);
    expect(codes(files, { [`${KEY}.webp`]: { source: "studio", license: "internal-model-release" } })).toEqual([]);
  });

  // TC-UNIT-HELP-007
  it("HELP-MEDIA-BUDGET above 8 MiB in total; missing folder is empty", () => {
    const big = still(240, 150, 4 * 1024 * 1024);
    expect(codes({ [`${KEY}.webp`]: big, [`${KEY}@2x.webp`]: big })).toContain("HELP-MEDIA-BUDGET");
    expect(helpMedia(join(tmpdir(), "help-media-missing"), {}, new Set())).toEqual([]);
  });

  it("builds the manifest", () => {
    const files = { [`${KEY}.webp`]: animated(), [`${KEY}@2x.webp`]: still(480, 300), [`${KEY}.poster.webp`]: still() };
    const total = Object.values(files).reduce((n, f) => n + f.length, 0);
    expect(helpMediaManifest(folder(files))).toEqual({
      version: 1,
      totalBytes: total,
      entries: {
        [KEY]: {
          file: `assets/help/${KEY}.webp`,
          hiDpiFile: `assets/help/${KEY}@2x.webp`,
          posterFile: `assets/help/${KEY}.poster.webp`,
          width: 240, height: 150, bytes: files[`${KEY}.webp`].length,
          animated: true, frames: 2, durationMs: 1000, loopCount: 2,
        },
      },
    });
  });
});

describe("tools/help-media", () => {
  const tool = (name: string) => fileURLToPath(new URL(`../../../../help-media/${name}`, import.meta.url));

  function repo(data: Uint8Array) {
    const root = folder({});
    for (const d of ["locales", "ui/public/assets/help", "tools/help-media"]) mkdirSync(join(root, d), { recursive: true });
    writeFileSync(join(root, "locales/vi.json"), JSON.stringify({ view: { clipping: { warning: { label: "x" } } } }));
    writeFileSync(join(root, "tools/help-media/sources.json"), JSON.stringify(sourced({ [`${KEY}.webp`]: 1 })));
    writeFileSync(join(root, `ui/public/assets/help/${KEY}.webp`), data);
    return root;
  }
  const build = (root: string) => spawnSync(process.execPath, [tool("build.ts"), "--root", root], { encoding: "utf8" });

  it("help:media writes build/help-media.json, and nothing when a rule fails", () => {
    const good = repo(still());
    expect(build(good).status).toBe(0);
    expect(JSON.parse(readFileSync(join(good, "build/help-media.json"), "utf8")).entries[KEY].loopCount).toBe(1);

    const bad = repo(still(320, 200));
    const res = build(bad);
    expect(res.status).toBe(1);
    expect(res.stdout).toContain("HELP-MEDIA-DIM");
    expect(existsSync(join(bad, "build/help-media.json"))).toBe(false);
  });

  it("encode.sh rejects a key that is not a tool-leaf path", () => {
    const res = spawnSync("bash", [tool("encode.sh"), "a.png", "../escape"], { encoding: "utf8" });
    expect(res.status).toBe(2);
    expect(res.stderr).toContain("key");
  });
});
