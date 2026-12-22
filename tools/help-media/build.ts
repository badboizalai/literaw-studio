// `pnpm help:media`: check ui/public/assets/help (HELP-MEDIA-*) and write build/help-media.json.
// Usage: node tools/help-media/build.ts [--root DIR]
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { helpMedia, helpMediaManifest } from "../i18n-check/src/rules/help/media.ts";
import { toolLeaves } from "../i18n-check/src/rules/help/uiKey.ts";

const i = process.argv.indexOf("--root");
const root = resolve(i >= 0 ? process.argv[i + 1] : fileURLToPath(new URL("../..", import.meta.url)));
const json = (path: string) => JSON.parse(readFileSync(join(root, path), "utf8"));
const dir = join(root, "ui/public/assets/help");

const diags = helpMedia(dir, json("tools/help-media/sources.json"), new Set(toolLeaves(json("locales/vi.json")).keys()));
for (const d of diags) console.log(`${d.file}: ${d.level}[${d.code}] ${d.message}`);
if (diags.some((d) => d.level === "error")) process.exit(1);

const manifest = helpMediaManifest(dir);
const out = join(root, "build");
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "help-media.json"), `${JSON.stringify(manifest, null, 2)}\n`);
// The folder is generated output: keep it out of git.
writeFileSync(join(out, ".gitignore"), "*\n");
console.log(`${Object.keys(manifest.entries).length} help media, ${manifest.totalBytes} bytes -> build/help-media.json`);
