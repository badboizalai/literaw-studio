// T-U05-10: HELP-ANCHOR-SEMANTIC (SPEC-U05 contracts/help-lint-rules.md §1).
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { helpAnchorSemantic } from "../../src/rules/help/anchorSemantic.ts";
import type { LocaleDoc } from "../../src/rules/help/uiKey.ts";
import { locate } from "../../src/schema.ts";

let guide: string;
beforeAll(() => {
  guide = mkdtempSync(join(tmpdir(), "help-guide-"));
  writeFileSync(
    join(guide, "03-co-ban.md"),
    `---\nkeywords: [khử mù]\n---\n# T\n\n## Tông: vùng sáng {#tong}\nKéo Phơi sáng trước.\n\n${"x ".repeat(200)}Độ rực\n\n## Cắt ảnh {#crop}\nTỉ lệ khung.\n`,
  );
});
afterAll(() => rmSync(guide, { recursive: true, force: true }));

function run(label: string, anchor = "03-co-ban#tong", reviewed: Record<string, string> = {}) {
  const text = JSON.stringify({ edit: { basic: { x: { label, guide_anchor: anchor } } } }, null, 2);
  const doc: LocaleDoc = { file: "locales/vi.json", tree: JSON.parse(text), lines: locate(text) };
  return helpAnchorSemantic(doc, guide, reviewed);
}

describe("HELP-ANCHOR-SEMANTIC", () => {
  // TC-UNIT-HELP-010
  it("accepts a label found in the heading, keywords or first 300 characters, ignoring marks and stop words", () => {
    expect(run("Vùng Sáng")).toEqual([]); // heading
    expect(run("Khử mù")).toEqual([]); // front-matter keywords
    expect(run("Phơi sáng")).toEqual([]); // section body
    expect(run("Phơi sáng của ảnh", "03-co-ban#tong")).toHaveLength(1); // "ảnh" is not a stop word
    expect(run("Tỉ lệ của khung", "03-co-ban#crop")).toEqual([]); // "của" is
    expect(run("phoi sang")).toEqual([]);
  });

  // TC-UNIT-HELP-010
  it("warns with the key when the label is only elsewhere, and skips reviewed keys", () => {
    const [d, ...rest] = run("Tỉ lệ khung");
    expect(rest).toEqual([]);
    expect([d.code, d.level, d.file]).toEqual(["HELP-ANCHOR-SEMANTIC", "warn", "locales/vi.json"]);
    expect(d.message).toContain("edit.basic.x.guide_anchor");
    expect(run("Độ rực")).toHaveLength(1); // beyond 300 characters
    expect(run("Tỉ lệ khung", "03-co-ban#tong", { "edit.basic.x": "ok" })).toEqual([]);
  });

  // TC-UNIT-HELP-010
  it("leaves broken anchors to I18N-ANCHOR", () => {
    expect(run("Eo", "99-none#tong")).toEqual([]);
    expect(run("Eo", "03-co-ban#none")).toEqual([]);
  });
});
