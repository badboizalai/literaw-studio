import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { generate } from "./gen.ts";

const root = new URL("../../../", import.meta.url);
const dir = new URL("crates/literaw-app/installer/lang/", root);
const check = process.argv.includes("--check");

for (const [locale, language] of [["vi", "VIETNAMESE"], ["en", "ENGLISH"]] as const) {
  const { common } = JSON.parse(readFileSync(new URL(`locales/${locale}.json`, root), "utf8"));
  const text = generate(common.installer, language);
  const out = new URL(`${locale}.nsh`, dir);
  if (check) {
    if (!existsSync(out) || readFileSync(out, "utf8") !== text) {
      console.error(`Installer language file ${locale}.nsh is stale. Run pnpm installer:lang and commit it.`);
      process.exitCode = 1;
    }
  } else {
    mkdirSync(dir, { recursive: true });
    writeFileSync(out, text);
  }
}
