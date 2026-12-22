// T-U05-03: textual HELP-* rules (SPEC-U05 contracts/help-lint-rules.md §1).
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { helpAnchorEn } from "../../src/rules/help/anchorEn.ts";
import { helpAnchorFormat } from "../../src/rules/help/anchorFormat.ts";
import { helpLongStruct } from "../../src/rules/help/longStruct.ts";
import { helpNoUrl } from "../../src/rules/help/noUrl.ts";
import { helpShortcut, type ShortcutDump } from "../../src/rules/help/shortcut.ts";
import { helpUiKey, type LocaleDoc } from "../../src/rules/help/uiKey.ts";
import { locate } from "../../src/schema.ts";

const LABELS = {
  vi: { when: "Khi nào dùng", typical: "Giá trị thường dùng", pitfall: "Lưu ý" },
  en: { when: "When to use", typical: "Typical values", pitfall: "Watch out" },
};
const LONG_VI =
  "Đây là phần mô tả. Khi nào dùng: khi ảnh bị tối. Giá trị thường dùng: từ 0 đến 1 EV. Lưu ý: đừng kéo quá tay.";

const leaf = (over: Record<string, string> = {}) => ({
  label: "Cảnh báo",
  tooltip_short: "Tô màu vùng cháy sáng.",
  tooltip_long: LONG_VI,
  guide_anchor: "03-co-ban#clipping",
  ...over,
});

function doc(loc: "vi" | "en", a: unknown): LocaleDoc {
  const text = JSON.stringify({ common: { tooltip: LABELS[loc] }, view: { clipping: { warning: a } } }, null, 2);
  return { file: `locales/${loc}.json`, tree: JSON.parse(text), lines: locate(text) };
}
const both = (vi: unknown = leaf(), en: unknown = leaf({ tooltip_long: "x" })) => ({
  vi: doc("vi", vi),
  en: doc("en", en),
});
const KEY = "view.clipping.warning";

let guide: string;
beforeAll(() => {
  guide = mkdtempSync(join(tmpdir(), "help-guide-"));
  writeFileSync(join(guide, "03-co-ban.md"), "# T\n\n## Clipping {#clipping}\n");
});
afterAll(() => rmSync(guide, { recursive: true, force: true }));

describe("HELP-SHORTCUT", () => {
  const dump = (keys: string[]): ShortcutDump => [{ actionId: "view.clipping", keys, toolKey: KEY }];
  const l = both(leaf({ tooltip_short: "Tô màu vùng cháy. Phím: J." }), leaf({ tooltip_short: "Clipping. Key: J" }));

  // TC-UNIT-HELP-004
  it("matches the registry, and warns with the line when the registry key changes", () => {
    expect(helpShortcut(l, dump(["KeyJ"]))).toEqual([]);
    const d = helpShortcut(l, dump(["KeyK"]));
    expect(d.map((x) => [x.code, x.level, x.file])).toEqual([
      ["HELP-SHORTCUT", "warn", "locales/vi.json"],
      ["HELP-SHORTCUT", "warn", "locales/en.json"],
    ]);
    expect(d[0].line).toBe(l.vi.lines.get(`${KEY}.tooltip_short`));
    expect(d[0].message).toContain("'J'");
  });

  it("normalizes KeyboardEvent codes, and warns when no action owns the key", () => {
    const b = both(leaf({ tooltip_short: "Phím tắt: \\" }), leaf({ tooltip_short: "Shortcut: Ctrl+Shift+1" }));
    expect(helpShortcut(b, dump(["Backslash", "Ctrl+Shift+Digit1"]))).toEqual([]);
    expect(helpShortcut(b, [])).toHaveLength(2);
  });
});

describe("HELP-ANCHOR-EN / HELP-ANCHOR-FORMAT", () => {
  // TC-UNIT-HELP-009
  it("flags an anchor missing from the en guide: warn before S8, error from S8", () => {
    const l = both(leaf(), leaf({ guide_anchor: "03-co-ban#sharpen" }));
    const [d] = helpAnchorEn(l.en, guide, 7);
    expect(d).toMatchObject({ code: "HELP-ANCHOR-EN", level: "warn", file: "locales/en.json" });
    expect(d.line).toBe(l.en.lines.get(`${KEY}.guide_anchor`));
    expect(d.message).toContain(KEY);
    expect(d.message).toContain("03-co-ban.md");
    expect(d.message).toContain("#sharpen");
    expect(helpAnchorEn(l.en, guide, 8)[0].level).toBe("error");
    expect(helpAnchorEn(doc("en", leaf({ guide_anchor: "06-chi-tiet#x" })), guide, 7)[0].message).toContain("not found");
    expect(helpAnchorEn(doc("en", leaf()), guide, 7)).toEqual([]);
  });

  // TC-UNIT-HELP-009
  it("errors on a bad format and on vi/en mismatch", () => {
    expect(helpAnchorFormat(both())).toEqual([]);
    const bad = helpAnchorFormat(both(leaf({ guide_anchor: "Co_Ban#X" }), leaf({ guide_anchor: "Co_Ban#X" })));
    expect(bad.map((d) => d.level)).toEqual(["error", "error"]);
    const [m] = helpAnchorFormat(both(leaf(), leaf({ guide_anchor: "03-co-ban#other" })));
    expect(m).toMatchObject({ code: "HELP-ANCHOR-FORMAT", level: "error", file: "locales/en.json" });
  });
});

describe("HELP-NO-URL", () => {
  // TC-UNIT-HELP-012
  it("errors on http(s):// or www. in tooltip_* of either locale", () => {
    expect(helpNoUrl(both())).toEqual([]);
    const l = both(
      leaf({ tooltip_long: "Xem https://example.com để biết thêm." }),
      leaf({ tooltip_short: "See WWW.example.com" }),
    );
    const d = helpNoUrl(l);
    expect(d.map((x) => [x.code, x.level])).toEqual([
      ["HELP-NO-URL", "error"],
      ["HELP-NO-URL", "error"],
    ]);
    expect(d[0].line).toBe(l.vi.lines.get(`${KEY}.tooltip_long`));
  });
});

describe("HELP-UI-KEY", () => {
  it("requires every UI key to be a tool-leaf with 4 fields in vi and en", () => {
    expect(helpUiKey(both(), [KEY])).toEqual([]);
    const d = helpUiKey(both(leaf(), leaf({ guide_anchor: " " })), [KEY, "edit.basic.nope"]);
    expect(d.map((x) => [x.level, x.file])).toEqual([
      ["error", "locales/vi.json"],
      ["error", "locales/en.json"],
      ["error", "locales/en.json"],
    ]);
    expect(d[1].message).toContain("guide_anchor");
  });
});

describe("HELP-LONG-STRUCT", () => {
  const tier = new Set([KEY]);
  const good = leaf({
    tooltip_long:
      "Describes the control. When to use: dark photos only. Typical values: zero to one EV. Watch out: do not overdo.",
  });

  it("accepts four labelled parts", () => {
    expect(helpLongStruct(both(leaf(), good), 8, tier)).toEqual([]);
  });

  it("warns on missing, short or misordered parts; error from S8 only for tier 1-2", () => {
    for (const bad of [
      "Không có nhãn nào ở đây cả.",
      "Đây là phần mô tả. Khi nào dùng: khi ảnh bị tối. Lưu ý: đừng kéo quá tay.",
      LONG_VI.replace("đừng kéo quá tay.", "ít."),
      "Đây là phần mô tả. Lưu ý: đừng kéo quá tay. Khi nào dùng: khi ảnh bị tối.",
    ]) {
      const l = both(leaf({ tooltip_long: bad }), good);
      expect(helpLongStruct(l, 7, tier).map((d) => d.level)).toEqual(["warn"]);
      expect(helpLongStruct(l, 8, tier)[0].level).toBe("error");
      expect(helpLongStruct(l, 8, new Set())[0].level).toBe("warn");
    }
  });

  it("reports missing section labels as warn before S8", () => {
    const l = both();
    l.vi.tree = { ...(l.vi.tree as object), common: {} };
    expect(helpLongStruct(l, 4, tier).map((d) => d.level)).toContain("warn");
    expect(helpLongStruct(l, 4, tier).map((d) => d.level)).not.toContain("error");
    expect(helpLongStruct(l, 8, tier).map((d) => d.level)).toContain("error");
  });
});
