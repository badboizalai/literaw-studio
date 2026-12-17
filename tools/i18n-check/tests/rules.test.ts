// T-F05-03: I18N-PLACEHOLDER / I18N-LEN / I18N-ANCHOR.
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, type Config } from "../src/check.ts";
import { parseIcu } from "../src/rules/placeholder.ts";
import { graphemeLength } from "../src/rules/length.ts";
import { slugify } from "../src/rules/anchor.ts";

const config: Config = JSON.parse(readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"));
const GUIDE = "docs/05-ux/user-guide/vi/03-a.md";

function repo(vi: unknown, en: unknown, src: Record<string, string> = {}): string {
  const root = mkdtempSync(join(tmpdir(), "i18n-"));
  mkdirSync(join(root, "locales"));
  writeFileSync(join(root, "locales/vi.json"), JSON.stringify(vi));
  writeFileSync(join(root, "locales/en.json"), JSON.stringify(en));
  for (const [p, t] of Object.entries(src)) {
    mkdirSync(join(root, p, ".."), { recursive: true });
    writeFileSync(join(root, p), t);
  }
  return root;
}
const ctl = (extra = {}) => ({ label: "L", tooltip_short: "s", tooltip_long: "l", ...extra });
const find = (r: ReturnType<typeof check>, code: string) => r.filter((d) => d.code === code);

describe("TC-UNIT-I18N-003 I18N-PLACEHOLDER", () => {
  it("parses ICU-lite and returns variable names", () => {
    expect(parseIcu("Lưu {name}")).toEqual({ vars: ["name"] });
    expect(parseIcu("{n, number} ảnh")).toEqual({ vars: ["n"] });
    expect(parseIcu("{count, plural, one {# photo} other {# photos of {user}}}")).toEqual({ vars: ["count", "user"] });
    expect(parseIcu("{g, select, f {{a}} other {b}}")).toEqual({ vars: ["a", "g"] });
  });
  it("quoted braces and doubled apostrophes are literal", () => {
    expect(parseIcu("Mẫu '{name}_{seq:3}' dùng")).toEqual({ vars: [] });
    expect(parseIcu("It''s {x}")).toEqual({ vars: ["x"] });
    expect(parseIcu("don't {x}")).toEqual({ vars: ["x"] });
  });
  it.each(["{name}_{seq:3}", "{", "}", "{a", "{}", "{a, plural, one {x}}", "{a, bogus}", "{a, plural, one {x} other {y}", "{1a}"])(
    "invalid: %j",
    (s) => expect(parseIcu(s)).toHaveProperty("error"),
  );
  it("flags the raw {name}_{seq:3} illustration with file/line", () => {
    const l = { a: { x: ctl({ tooltip_long: "Ví dụ {name}_{seq:3}" }) } };
    const d = find(check(repo(l, l), config), "PLACEHOLDER_INVALID");
    expect(d.length).toBe(2);
    expect(d[0].message).toContain("a.x.tooltip_long");
  });
  it("PLACEHOLDER_MISMATCH on differing variable sets (plural-aware); equal sets pass", () => {
    const vi = { a: { x: "{count, plural, one {# ảnh} other {# ảnh}}" } };
    const ok = { a: { x: "{count, plural, one {# photo} other {# photos}}" } };
    const bad = { a: { x: "{n, plural, one {# photo} other {# photos}}" } };
    expect(find(check(repo(vi, ok), config), "PLACEHOLDER_MISMATCH")).toEqual([]);
    expect(find(check(repo(vi, bad), config), "PLACEHOLDER_MISMATCH")).toHaveLength(1);
  });
});

describe("TC-UNIT-I18N-012 I18N-LEN (graphemes)", () => {
  it("counts grapheme clusters, not code points", () => {
    expect(graphemeLength("👨‍👩‍👧")).toBe(1);
    expect(graphemeLength("e\u0301")).toBe(1);
    expect(graphemeLength("abc")).toBe(3);
  });
  it("tooltip_short: 80 graphemes pass (even if > 80 code points), 81 fail", () => {
    const fam = "👨‍👩‍👧";
    const ok = { m: { t: ctl({ tooltip_short: fam.repeat(80) }) } };
    expect(find(check(repo(ok, ok), config), "TOOLTIP_TOO_LONG")).toEqual([]);
    const bad = { m: { t: ctl({ tooltip_short: fam.repeat(81) }) } };
    expect(find(check(repo(bad, bad), config), "TOOLTIP_TOO_LONG")).toHaveLength(2);
  });
  it("label <= 28 and tooltip_long <= 600", () => {
    const l = { m: { t: ctl({ label: "x".repeat(29), tooltip_long: "y".repeat(601) }) } };
    const msg = find(check(repo(l, l), config), "TOOLTIP_TOO_LONG").map((d) => d.message).join();
    expect(msg).toContain("m.t.label");
    expect(msg).toContain("m.t.tooltip_long");
    const ok = { m: { t: ctl({ label: "x".repeat(28), tooltip_long: "y".repeat(600) }) } };
    expect(find(check(repo(ok, ok), config), "TOOLTIP_TOO_LONG")).toEqual([]);
  });
});

describe("TC-UNIT-I18N-013 I18N-ANCHOR", () => {
  const guide = "# T\n\n## Cân bằng trắng {#can-bang-trang}\n\n## Phơi sáng\n\n## Đường cong\n";
  const run = (anchor: string, enAnchor = anchor) =>
    check(
      repo({ m: { t: ctl({ guide_anchor: anchor }) } }, { m: { t: ctl({ guide_anchor: enAnchor }) } }, { [GUIDE]: guide }),
      config,
    );
  it("slugify strips diacritics and maps đ", () => {
    expect(slugify("Phơi sáng")).toBe("phoi-sang");
    expect(slugify("Đường cong & màu")).toBe("duong-cong-mau");
  });
  it("explicit {#id} and diacritic-free slug fallback resolve", () => {
    for (const a of ["03-a#can-bang-trang", "03-a#phoi-sang", "03-a#duong-cong"]) {
      expect(find(run(a), "ANCHOR_UNKNOWN")).toEqual([]);
    }
  });
  it("unknown heading is error in vi, warn in en", () => {
    const d = find(run("03-a#khong-co"), "ANCHOR_UNKNOWN");
    expect(d.find((x) => x.file.endsWith("vi.json"))?.level).toBe("error");
    expect(d.find((x) => x.file.endsWith("en.json"))?.level).toBe("warn");
  });
  it("missing guide file is reported; absent guide dir skips the rule", () => {
    expect(find(run("99-zz#x"), "ANCHOR_UNKNOWN")[0].message).toContain("99-zz.md");
    const l = { m: { t: ctl({ guide_anchor: "03-a#x" }) } };
    expect(find(check(repo(l, l), config), "ANCHOR_UNKNOWN")).toEqual([]);
  });
});
