import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { generate } from "./gen.mjs";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const out = `${root}ui/src/lib/i18n/keys.gen.ts`;
const text = generate(JSON.parse(readFileSync(`${root}locales/vi.json`, "utf8")));

if (process.argv.includes("--check")) {
  if (readFileSync(out, "utf8") !== text) {
    console.error("keys.gen.ts is stale; run `pnpm i18n:gen` and commit.");
    process.exit(1);
  }
} else {
  writeFileSync(out, text);
}
