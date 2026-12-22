// HELP-MEDIA-* (SPEC-U05 REQ-U05-07, contracts/help-lint-rules.md) and the help-media.json content.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Diagnostic } from "../../check.ts";
import { readWebp, type WebpInfo } from "./mediaWebp.ts";

/** tools/help-media/sources.json, keyed by file name. */
export type MediaSources = Record<string, { source?: string; license?: string; releaseRef?: string }>;

const LICENSES = new Set(["CC0-1.0", "internal-model-release"]);
const MAX_FILE = 80 * 1024;
const MAX_TOTAL = 8 * 1024 * 1024;
const MAX_MS = 3000;
const MAX_FRAMES = 90;
// Same shape as `file` in help-media.schema.json: <tool-leaf key>[@2x|.poster].webp
const NAME = /^([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+?)(@2x|\.poster)?\.webp$/;

interface MediaFile {
  name: string;
  bytes: number;
  info: WebpInfo | null;
}

function scan(dir: string): MediaFile[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => !e.isDirectory() && !e.name.startsWith("."))
    .map((e) => {
      const path = join(e.parentPath, e.name);
      const data = readFileSync(path);
      return { name: path.slice(dir.length + 1).replaceAll("\\", "/"), bytes: data.length, info: readWebp(data) };
    })
    .sort((a, b) => (a.name < b.name ? -1 : 1));
}

/** `dir` is ui/public/assets/help, `toolKeys` the tool-leaf paths of the base locale. */
export function helpMedia(dir: string, sources: MediaSources, toolKeys: Set<string>): Diagnostic[] {
  const out: Diagnostic[] = [];
  const add = (code: string, level: Diagnostic["level"], name: string, message: string) =>
    out.push({ code: `HELP-MEDIA-${code}`, level, file: `ui/public/assets/help${name && `/${name}`}`, message });
  const files = scan(dir);
  const byName = new Map(files.map((f) => [f.name, f]));
  for (const { name, bytes, info } of files) {
    const entry = sources[name];
    if (!entry?.source?.trim() || !LICENSES.has(entry.license ?? "")) {
      add("SOURCE", "error", name, `needs {source, license: ${[...LICENSES].join(" | ")}} in tools/help-media/sources.json`);
    }
    if (bytes > MAX_FILE) add("SIZE", "error", name, `${bytes} bytes (max ${MAX_FILE})`);
    const m = NAME.exec(name);
    if (!m || !info) {
      add("FORMAT", "error", name, "must be a WebP file named <tool.key>[@2x|.poster].webp");
      continue;
    }
    const [, key, suffix] = m;
    const [w, h] = suffix === "@2x" ? [480, 300] : [240, 150];
    if (info.width !== w || info.height !== h) add("DIM", "error", name, `${info.width}x${info.height} (expected ${w}x${h})`);
    if (!toolKeys.has(key)) add("ORPHAN", "warn", name, `no tool '${key}' in the locale`);
    if (!info.animated) continue;
    const why = [
      suffix === ".poster" && "poster must be a still image",
      info.loopCount !== 2 && `loop count ${info.loopCount} (expected 2)`,
      info.durationMs > MAX_MS && `${info.durationMs} ms (max ${MAX_MS})`,
      info.frames > MAX_FRAMES && `${info.frames} frames (max ${MAX_FRAMES})`,
      suffix !== ".poster" && !byName.has(`${key}.poster.webp`) && `missing ${key}.poster.webp`,
    ].filter(Boolean);
    if (why.length) add("LOOP", "error", name, why.join("; "));
  }
  const total = files.reduce((n, f) => n + f.bytes, 0);
  if (total > MAX_TOTAL) add("BUDGET", "error", "", `${total} bytes in total (max ${MAX_TOTAL})`);
  return out;
}

/** help-media.json (help-media.schema.json). Call only when `helpMedia` reports no error. */
export function helpMediaManifest(dir: string) {
  const files = scan(dir);
  const byName = new Map(files.map((f) => [f.name, f]));
  const entries: Record<string, unknown> = {};
  for (const { name, bytes, info } of files) {
    const [, key, suffix] = NAME.exec(name) ?? [];
    if (!key || suffix || !info) continue;
    const variant = (field: string, s: string) =>
      byName.has(`${key}${s}.webp`) ? { [field]: `assets/help/${key}${s}.webp` } : {};
    entries[key] = {
      file: `assets/help/${name}`,
      ...variant("hiDpiFile", "@2x"),
      ...variant("posterFile", ".poster"),
      width: 240,
      height: 150,
      bytes,
      animated: info.animated,
      frames: info.frames,
      durationMs: info.durationMs,
      loopCount: info.loopCount,
    };
  }
  return { version: 1, totalBytes: files.reduce((n, f) => n + f.bytes, 0), entries };
}
