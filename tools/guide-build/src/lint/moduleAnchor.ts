import { HOME_ANCHOR, moduleAnchors } from "../../../../ui/src/lib/guide/moduleAnchors.ts";
import type { LintDiagnostic } from "./lint.ts";

export function lintModuleAnchors(vi: ReadonlyMap<string, { anchors: ReadonlySet<string> }>): LintDiagnostic[] {
  const diagnostics: LintDiagnostic[] = [];
  for (const ref of [...Object.values(moduleAnchors), HOME_ANCHOR]) {
    const [file, id] = ref.split("#");
    if (!vi.get(file)?.anchors.has(id)) {
      diagnostics.push({
        code: "GUIDE-MODULE-ANCHOR", level: "error", file: `vi/${file}.md`, line: 1,
        message: `thiếu anchor mở sổ hướng dẫn: ${ref}`,
      });
    }
  }
  return diagnostics;
}
