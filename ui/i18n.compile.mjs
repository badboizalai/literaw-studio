// Build step (CHG-010): nested ../locales/*.json -> flat keys -> Paraglide modules in .i18n-build/.
// The locale list comes from _meta.json only, so a new language needs no code change (REQ-F05-21).
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { compile } from "@inlang/paraglide-js";

const ui = import.meta.dirname;
const plugin = join(ui, "node_modules/@inlang/plugin-icu1/dist/index.js");
const localesDir = resolve(ui, "../locales");

const flatten = (node, prefix = "", out = {}) => {
  for (const [k, v] of Object.entries(node)) {
    if (typeof v === "object") flatten(v, `${prefix}${k}.`, out);
    else out[prefix + k] = v;
  }
  return out;
};
const read = (dir, name) => JSON.parse(readFileSync(join(dir, `${name}.json`), "utf8"));

export async function compileI18n(dir = localesDir, outRoot = join(ui, ".i18n-build")) {
  const locales = Object.keys(read(dir, "_meta"));
  const project = join(outRoot, "project.inlang");
  mkdirSync(project, { recursive: true });
  const flat = Object.fromEntries(locales.map((id) => [id, flatten(read(dir, id))]));
  const keys = [...new Set(Object.values(flat).flatMap(Object.keys))];
  // Paraglide silently falls back to vi; the adapter needs the gaps to apply REQ-F05-07 (en).
  const missing = Object.fromEntries(locales.map((id) => [id, keys.filter((k) => !(k in flat[id]))]));
  for (const id of locales) writeFileSync(join(outRoot, `${id}.json`), JSON.stringify(flat[id]));
  writeFileSync(join(outRoot, "missing.json"), JSON.stringify(missing));
  writeFileSync(
    join(project, "settings.json"),
    JSON.stringify({
      baseLocale: "vi",
      locales,
      modules: [`./${relative(outRoot, plugin)}`], // local npm install, never a CDN URL
      "plugin.inlang.icu-messageformat-1": { pathPattern: "./{locale}.json" },
    }),
  );
  await compile({
    project,
    outdir: join(outRoot, "paraglide"),
    strategy: ["globalVariable", "baseLocale"],
    emitTsDeclarations: true,
  });
  splitIndex(join(outRoot, "paraglide", "messages"));
}

// Long tooltips are most of the catalogue's bytes: their own index, so the app can import() them.
function splitIndex(dir) {
  for (const ext of ["js", "d.ts"]) {
    const lines = readFileSync(join(dir, `_index.${ext}`), "utf8").split("\n");
    const long = (line) => line.includes("_tooltip_long");
    writeFileSync(join(dir, `_core.${ext}`), lines.filter((l) => !long(l)).join("\n"));
    writeFileSync(join(dir, `_long.${ext}`), lines.filter(long).join("\n"));
  }
}

/** Vite plugin: compile before dev/build/test and again when a locale file changes. */
export function i18nPlugin() {
  return {
    name: "literaw-i18n",
    async buildStart() {
      for (const name of ["_meta", ...Object.keys(read(localesDir, "_meta"))])
        this.addWatchFile(join(localesDir, `${name}.json`));
      await compileI18n();
    },
    async watchChange(file) {
      if (resolve(file).startsWith(localesDir)) await compileI18n();
    },
  };
}

if (process.argv[1] === join(ui, "i18n.compile.mjs")) await compileI18n();
