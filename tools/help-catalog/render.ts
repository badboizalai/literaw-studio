// docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md from locales (SPEC-U05 REQ-U05-02, DEC-101).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { toolLeaves } from "../i18n-check/src/rules/help/uiKey.ts";

export const CATALOG = "docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md";

export interface CatalogInput {
  vi: unknown;
  en: unknown;
  /** locales/_notes/vi.notes.json: tool-leaf key -> note; "*" is the note for the whole catalog. */
  notes: Record<string, string>;
  /** tool-leaf keys that have a media file */
  media: Set<string>;
}

/** Table cell: undo ICU brace quoting ('{' -> {) and keep the row on one line. */
const cell = (v: unknown) =>
  typeof v === "string" ? v.replace(/'([{}])'/g, "$1").replaceAll("|", "\\|").replace(/\r?\n/g, "<br>") : "";

export function renderCatalog({ vi, en, notes, media }: CatalogInput): string {
  const enLeaves = toolLeaves(en);
  // Grouped by parent path, in vi.json order, so that editing one string changes one line.
  const groups = new Map<string, string[]>();
  for (const [key, v] of toolLeaves(vi)) {
    const e = enLeaves.get(key);
    const module = key.slice(0, key.lastIndexOf("."));
    const cells = [
      `\`${key}\``,
      ...[v, e].flatMap((n) => [cell(n?.label), cell(n?.tooltip_short), cell(n?.tooltip_long)]),
      v.guide_anchor ? `\`${cell(v.guide_anchor)}\`` : "",
      media.has(key) ? "✓" : "",
      cell(notes[key]),
    ];
    if (!groups.has(module)) groups.set(module, []);
    groups.get(module)!.push(`| ${cells.join(" | ")} |`);
  }
  const out = [
    "# 04 — Catalog nội dung Tooltip (VI/EN)",
    "",
    "<!-- Tệp sinh tự động bằng `pnpm help:catalog`. Không sửa tay. -->",
    "",
    "- **Nguồn sự thật**: `locales/vi.json`, `locales/en.json` (DEC-101). Sửa chữ ở đó rồi chạy `pnpm help:catalog`; ghi chú ở `locales/_notes/vi.notes.json`.",
    "- **Chủ sở hữu**: UX Lead + Trend Curator (nội dung), Frontend (nhập key).",
    "- **Liên kết**: [03_TOOLTIP_SYSTEM_SPEC.md](03_TOOLTIP_SYSTEM_SPEC.md), [06_USER_GUIDE_STRUCTURE.md](06_USER_GUIDE_STRUCTURE.md), `../06-research/07_TREND_VIETNAM.md`",
    "",
  ];
  if (notes["*"]) out.push(`> ${cell(notes["*"])}`, "");
  for (const [module, rows] of groups) {
    out.push(
      `## ${module}`,
      "",
      "| Key | VI nhãn | VI ngắn | VI dài | EN label | EN short | EN long | Anchor | Media | Ghi chú |",
      "|---|---|---|---|---|---|---|---|---|---|",
      ...rows,
      "",
    );
  }
  return out.join("\n");
}

export function generateCatalog(root: string): string {
  const json = (rel: string) => JSON.parse(readFileSync(join(root, rel), "utf8"));
  const dir = join(root, "ui/public/assets/help");
  const files = existsSync(dir) ? readdirSync(dir) : [];
  return renderCatalog({
    vi: json("locales/vi.json"),
    en: json("locales/en.json"),
    notes: json("locales/_notes/vi.notes.json"),
    media: new Set(files.filter((f) => f.endsWith(".webp")).map((f) => f.replace(/(@2x|\.poster)?\.webp$/, ""))),
  });
}
