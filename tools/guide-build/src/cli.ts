// `pnpm guide:build` and `pnpm guide:lint [--json] [--report] [--out DIR] [--sprint S8]`.
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { buildGuide, GUIDE_OUT, GUIDE_SRC } from "./build.ts";
import { lintGuide, LOCALES_DIR } from "./lint/lint.ts";
import { writeReport } from "./report.ts";

export interface CliIo {
  stdout: (line: string) => void;
  stderr: (line: string) => void;
}

export function runCli(
  args: string[],
  io: CliIo = { stdout: (s) => console.log(s), stderr: (s) => console.error(s) },
): number {
  const opt = (name: string, dflt: string): string => {
    const i = args.indexOf(name);
    return i >= 0 && args[i + 1] ? args[i + 1] : dflt;
  };

  if (args[0] === "lint") {
    const repoRoot = fileURLToPath(new URL("../../..", import.meta.url));
    const result = lintGuide({
      srcDir: resolve(opt("--src", GUIDE_SRC)),
      outDir: resolve(opt("--out-guide", GUIDE_OUT)),
      localesDir: resolve(opt("--locales", LOCALES_DIR)),
      sprint: opt("--sprint", "S6"),
    });
    if (args.includes("--report")) {
      writeReport(result, resolve(opt("--out", join(repoRoot, "build"))));
    }
    if (args.includes("--json")) {
      io.stdout(JSON.stringify(result.diagnostics));
    } else {
      for (const d of result.diagnostics) {
        io.stdout(`${d.file}:${d.line}: ${d.level}[${d.code}] ${d.message}`);
      }
      const errors = result.diagnostics.filter((d) => d.level === "error").length;
      const warns = result.diagnostics.length - errors;
      io.stderr(`guide:lint (${result.sprint}): ${errors} lỗi, ${warns} cảnh báo`);
    }
    return result.hasErrors ? 1 : 0;
  }

  const { diagnostics } = buildGuide();
  for (const d of diagnostics) io.stderr(`${d.file}:${d.line} ${d.code} ${d.message}`);
  io.stdout(`guide:build: xong, ${diagnostics.length} vấn đề nội dung`);
  return 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.exit(runCli(process.argv.slice(2)));
}
