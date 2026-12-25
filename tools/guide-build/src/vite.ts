import { resolve, sep } from "node:path";
import { buildGuide, GUIDE_SRC } from "./build.ts";

export function guidePlugin() {
  const build = () => {
    const { diagnostics } = buildGuide();
    if (diagnostics.length) console.warn(`guide: ${diagnostics.length} vấn đề nội dung (xem \`pnpm guide:build\`)`);
  };
  return {
    name: "literaw-guide",
    buildStart(this: { addWatchFile(path: string): void }) {
      if (process.env.VITEST) return;
      this.addWatchFile(GUIDE_SRC);
      build();
    },
    watchChange(file: string) {
      if (!process.env.VITEST && resolve(file).startsWith(GUIDE_SRC + sep)) build();
    },
  };
}
