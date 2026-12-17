// CLI: `pnpm i18n:check [--root DIR] [--config FILE] [--json] [--verbose]`. Exit 1 on any error-level finding.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { check, type Config } from "./check.ts";

const args = process.argv.slice(2);
const opt = (name: string, dflt: string) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : dflt;
};
const root = resolve(opt("--root", new URL("../../..", import.meta.url).pathname));
const cfgPath = resolve(opt("--config", new URL("../i18n-check.config.json", import.meta.url).pathname));
const cfg = JSON.parse(readFileSync(cfgPath, "utf8")) as Config;

const t0 = performance.now();
const diags = check(root, cfg);
const verbose = args.includes("--verbose");
if (args.includes("--json")) {
  console.log(JSON.stringify(diags.filter((d) => verbose || d.code !== "KEY_UNUSED")));
  process.exit(diags.some((d) => d.level === "error") ? 1 : 0);
}
const unused = diags.filter((d) => d.code === "KEY_UNUSED").length;
if (unused > 0 && !verbose) console.log(`(${unused} KEY_UNUSED warnings hidden; use --verbose)`);
for (const d of diags) {
  if (d.code === "KEY_UNUSED" && !verbose) continue;
  console.log(`${d.file}${d.line ? `:${d.line}` : ""}: ${d.level}[${d.code}] ${d.message}`);
}
const errors = diags.filter((d) => d.level === "error").length;
const warns = diags.length - errors;
console.error(`i18n-check: ${errors} error(s), ${warns} warning(s) in ${(performance.now() - t0).toFixed(0)} ms`);
process.exit(errors > 0 ? 1 : 0);
