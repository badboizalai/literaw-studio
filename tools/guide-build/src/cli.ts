// `pnpm guide:build`. Content problems are printed only; failing on them is `guide:lint` (T-U06-02).
import { buildGuide } from "./build.ts";

const { diagnostics } = buildGuide();
for (const d of diagnostics) console.warn(`${d.file}:${d.line} ${d.code} ${d.message}`);
console.log(`guide:build: xong, ${diagnostics.length} vấn đề nội dung`);
