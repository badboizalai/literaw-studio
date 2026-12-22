// `pnpm build:registries`: build/help-keys.json + build/shortcuts.json (SPEC-U05 REQ-U05-14, CHG-0036).
// Usage: node tools/help-keys/build.mjs [outDir]
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import literaw from "../eslint-plugin-literaw/src/index.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url));
const ui = join(root, "ui");
const out = resolve(process.argv[2] ?? join(root, "build"));

// This folder is not a package: the lint dependencies are the ones `ui` already has.
const require = createRequire(join(ui, "package.json"));
const load = (name) => import(pathToFileURL(require.resolve(name)).href);
const { ESLint } = await load("eslint");
const { default: svelteParser, ...svelteExports } = await load("svelte-eslint-parser");
const { default: tseslint } = await load("typescript-eslint");

mkdirSync(out, { recursive: true });
const raw = join(out, "help-keys.raw");
rmSync(raw, { force: true });

const eslint = new ESLint({
  cwd: ui,
  overrideConfigFile: true,
  overrideConfig: {
    files: ["**/*.svelte"],
    languageOptions: { parser: svelteParser ?? svelteExports, parserOptions: { parser: tseslint.parser } },
    linterOptions: { reportUnusedDisableDirectives: "off" },
    plugins: { literaw },
    rules: { "literaw/require-help-key": ["error", { emitHelpKeys: raw }] },
  },
});
// A file that does not parse would drop its keys silently.
const broken = (await eslint.lintFiles(["src/**/*.svelte"])).filter((r) => r.messages.some((m) => m.fatal));
if (broken.length) throw new Error(`parse error in ${broken.map((r) => r.filePath).join(", ")}`);

// CHG-0036 §4: no panel registers yet, so the shortcut table is the only registry to dump.
const { actions } = JSON.parse(readFileSync(join(ui, "src/lib/shell/registry/shortcuts.default.json"), "utf8"));
const shortcuts = actions
  .map(({ actionId, keys, toolKey }) => ({ actionId, keys, toolKey }))
  .sort((a, b) => (a.actionId < b.actionId ? -1 : 1));
const literal = readFileSync(raw, "utf8").split("\n").filter(Boolean);
rmSync(raw);
const keys = [...new Set([...literal, ...shortcuts.map((a) => a.toolKey)])].sort();

const write = (name, data) => writeFileSync(join(out, name), `${JSON.stringify(data, null, 2)}\n`);
write("help-keys.json", keys);
write("shortcuts.json", shortcuts);
// The default folder is generated output: keep it out of git.
writeFileSync(join(out, ".gitignore"), "*\n");
console.log(`${keys.length} help keys, ${shortcuts.length} shortcuts -> ${out}`);
