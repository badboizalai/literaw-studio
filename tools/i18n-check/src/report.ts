// HELP-COVERAGE report (SPEC-U05 REQ-U05-22, contracts/help-lint-rules.md §3-4).
// Usage: node src/report.ts [--sprint S4] [--out DIR] [--gate]. Run `pnpm build:registries` first.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseLong, type SectionLabels } from "../../../ui/src/lib/help/parseLong.ts";
import { guideAnchors } from "./rules/anchor.ts";
import { helpAnchorSemantic } from "./rules/help/anchorSemantic.ts";
import { toolLeaves, type Locales } from "./rules/help/uiKey.ts";

/** Minimum ratios per sprint; vi fields, en fields and vi anchors are always 100 %. */
const THRESHOLDS: Record<string, { anchorValidEn: number; media: number }> = {
  S4: { anchorValidEn: 0.3, media: 0 },
  S5: { anchorValidEn: 0.6, media: 0.2 },
  S6: { anchorValidEn: 0.6, media: 0.2 },
  S7: { anchorValidEn: 0.85, media: 0.5 },
  S8: { anchorValidEn: 1, media: 0.8 },
};
const FIELDS = ["label", "tooltip_short", "tooltip_long", "guide_anchor"];
const PARTS = ["what", "when", "typical", "pitfall"] as const;

export interface Input {
  locales: Locales;
  uiKeys: string[];
  guideDirs: Record<string, string>;
  mediaDir: string;
  reviewed: Record<string, string>;
}

export function coverage(input: Input, sprint: string, commit = "") {
  const limit = THRESHOLDS[sprint];
  if (!limit) throw new Error(`unknown sprint '${sprint}' (${Object.keys(THRESHOLDS).join(", ")})`);
  const { uiKeys } = input;
  if (!uiKeys.length) throw new Error("no UI keys: run `pnpm build:registries`");
  const ratio = (ok: (key: string) => unknown) => uiKeys.filter(ok).length / uiKeys.length;
  const missing = new Set<string>();

  const byLocale: Record<string, { complete4: number; longStructured: number; anchorValid: number }> = {};
  for (const [loc, doc] of Object.entries(input.locales)) {
    const leaves = toolLeaves(doc.tree);
    const labels = (doc.tree as { common?: { tooltip?: SectionLabels } }).common?.tooltip;
    const anchors = new Map<string, Set<string> | undefined>();
    const complete = (key: string) => FIELDS.every((f) => String(leaves.get(key)?.[f] ?? "").trim());
    for (const key of uiKeys) if (!complete(key)) missing.add(key);
    byLocale[loc] = {
      complete4: ratio(complete),
      longStructured: ratio((key) => {
        const raw = leaves.get(key)?.tooltip_long;
        if (typeof raw !== "string" || !labels?.when) return false;
        const long = parseLong(raw, labels);
        return !long.unstructured && PARTS.every((p) => long[p]);
      }),
      anchorValid: ratio((key) => {
        const [file, anchor] = String(leaves.get(key)?.guide_anchor ?? "").split("#");
        if (!anchor) return false;
        if (!anchors.has(file)) anchors.set(file, guideAnchors(input.guideDirs[loc], file));
        return anchors.get(file)?.has(anchor);
      }),
    };
  }

  const media = new Set(existsSync(input.mediaDir) ? readdirSync(input.mediaDir) : []);
  // shortcut: every UI key counts as Tier 1; filter by UI level once panels register one (SPEC-U01).
  const withMedia = uiKeys.filter((key) => media.has(`${key}.webp`));

  const byModule: Record<string, { missing: string[]; anchorSemanticWarn: string[] }> = {};
  const at = (key: string) => (byModule[key.split(".")[0]] ??= { missing: [], anchorSemanticWarn: [] });
  for (const key of [...missing].sort()) at(key).missing.push(key);
  for (const d of helpAnchorSemantic(input.locales.vi, input.guideDirs.vi, input.reviewed)) {
    const key = /^'(.+)\.guide_anchor'/.exec(d.message)?.[1];
    if (key) at(key).anchorSemanticWarn.push(key);
  }

  return {
    generatedAt: new Date().toISOString(),
    commit,
    sprint,
    totals: { toolLeaves: toolLeaves(input.locales.vi.tree).size, uiKeys: uiKeys.length },
    byLocale,
    media: {
      withMedia: withMedia.length,
      bytes: withMedia.reduce((n, key) => n + readFileSync(join(input.mediaDir, `${key}.webp`)).length, 0),
    },
    byModule,
    thresholds: { complete4: 1, ...limit },
    pass:
      byLocale.vi.complete4 === 1 &&
      byLocale.en.complete4 === 1 &&
      byLocale.vi.anchorValid === 1 &&
      byLocale.en.anchorValid >= limit.anchorValidEn &&
      withMedia.length / uiKeys.length >= limit.media,
  };
}

export function toMarkdown(r: ReturnType<typeof coverage>): string {
  const pct = (v: number) => `${(v * 100).toFixed(0)} %`;
  const modules = Object.entries(r.byModule).map(
    ([name, m]) => `| ${name} | ${m.missing.join(", ") || "—"} | ${m.anchorSemanticWarn.length} |`,
  );
  return [
    `# Help coverage — ${r.sprint}: ${r.pass ? "PASS" : "BELOW THRESHOLD"}`,
    "",
    `UI keys: ${r.totals.uiKeys} · tool-leaves: ${r.totals.toolLeaves} · media: ${r.media.withMedia}/${r.totals.uiKeys} (min ${pct(r.thresholds.media)})`,
    "",
    "| locale | 4 fields (min 100 %) | long structured | anchor valid |",
    "|---|---|---|---|",
    ...Object.entries(r.byLocale).map(
      ([loc, v]) => `| ${loc} | ${pct(v.complete4)} | ${pct(v.longStructured)} | ${pct(v.anchorValid)} |`,
    ),
    "",
    `Minimum anchor valid: vi 100 %, en ${pct(r.thresholds.anchorValidEn)}.`,
    "",
    "| module | missing keys | anchor semantic warnings |",
    "|---|---|---|",
    ...modules,
    "",
  ].join("\n");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const opt = (name: string, dflt: string) => (args.includes(name) ? args[args.indexOf(name) + 1] : dflt);
  const root = fileURLToPath(new URL("../../..", import.meta.url));
  const out = resolve(opt("--out", join(root, "build")));
  const json = (path: string) => JSON.parse(readFileSync(join(root, path), "utf8"));
  const doc = (loc: string) => ({ file: `locales/${loc}.json`, tree: json(`locales/${loc}.json`), lines: new Map<string, number>() });
  const guide = (loc: string) => join(root, "docs/05-ux/user-guide", loc);
  const report = coverage(
    {
      locales: { vi: doc("vi"), en: doc("en") },
      uiKeys: json("build/help-keys.json"),
      guideDirs: { vi: guide("vi"), en: guide("en") },
      mediaDir: join(root, "ui/public/assets/help"),
      reviewed: json("locales/_help_anchor_reviewed.json"),
    },
    opt("--sprint", "S4"),
    execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: root, encoding: "utf8" }).trim(),
  );
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "help-coverage.json"), `${JSON.stringify(report, null, 2)}\n`);
  writeFileSync(join(out, "help-coverage.md"), toMarkdown(report));
  console.log(toMarkdown(report));
  if (args.includes("--gate") && !report.pass) process.exit(1);
}
