// HELP-CATALOG-SYNC (SPEC-U05 REQ-U05-02): the committed catalog equals the output of `pnpm help:catalog`.
import type { Diagnostic } from "../../check.ts";
import { CATALOG } from "../../../../help-catalog/render.ts";

export function helpCatalogSync(actual: string, expected: string): Diagnostic[] {
  const have = actual.replaceAll("\r\n", "\n");
  if (have === expected) return [];
  const rows = (text: string) => text.split("\n").filter((l) => l.startsWith("| `"));
  const [a, b] = [new Set(rows(have)), new Set(rows(expected))];
  const keys = new Set(
    [...[...a].filter((l) => !b.has(l)), ...[...b].filter((l) => !a.has(l))].map((l) => l.split("`")[1]),
  );
  const what = keys.size ? `out of date for ${[...keys].join(", ")}` : "differs from the generated file";
  return [{ code: "HELP-CATALOG-SYNC", level: "error", file: CATALOG, message: `${what}; run \`pnpm help:catalog\`` }];
}
