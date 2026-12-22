// `pnpm help:catalog`: regenerate the tooltip catalog from locales.
import { writeFileSync } from "node:fs";
import { CATALOG, generateCatalog } from "./render.ts";

const root = new URL("../..", import.meta.url).pathname;
writeFileSync(root + CATALOG, generateCatalog(root));
console.log(`help:catalog -> ${CATALOG}`);
