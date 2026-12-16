// TC-UNIT-FND-010, TC-UNIT-FND-011: i18n-check rules.
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, flatten, type Config } from "../src/check.ts";

const config: Config = JSON.parse(
  readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"),
);

function repo(vi: unknown, en: unknown, src: Record<string, string> = {}): string {
  const root = mkdtempSync(join(tmpdir(), "i18n-"));
  mkdirSync(join(root, "locales"));
  writeFileSync(join(root, "locales/vi.json"), typeof vi === "string" ? vi : JSON.stringify(vi));
  writeFileSync(join(root, "locales/en.json"), typeof en === "string" ? en : JSON.stringify(en));
  for (const [p, t] of Object.entries(src)) {
    mkdirSync(join(root, p, ".."), { recursive: true });
    writeFileSync(join(root, p), t);
  }
  return root;
}
const codes = (r: ReturnType<typeof check>) => r.map((d) => d.code);
const ctl = (extra = {}) => ({ label: "L", tooltip_short: "s", tooltip_long: "l", ...extra });

describe("flatten", () => {
  it("nested and flat forms are equivalent (order independent)", () => {
    const a = flatten({ a: { b: "1", c: "2" }, d: { e: "3" } });
    const b = flatten({ d: { e: "3" }, a: { c: "2", b: "1" } });
    expect([...a].sort()).toEqual([...b].sort());
    expect(a.get("a.b")).toBe("1");
  });
});

describe("TC-UNIT-FND-010 parity / placeholder / key format", () => {
  it("passes on identical locales", () => {
    const l = { common: { save: "Lưu {name}" } };
    const r = check(repo(l, { common: { save: "Save {name}" } }), config);
    expect(r.filter((d) => d.level === "error")).toEqual([]);
  });
  it("KEY_PARITY when en misses a key (and vice versa)", () => {
    const r = check(repo({ a: { x: "1", y: "2" } }, { a: { x: "1" } }), config);
    expect(codes(r)).toContain("KEY_PARITY");
    const r2 = check(repo({ a: { x: "1" } }, { a: { x: "1", z: "3" } }), config);
    expect(codes(r2)).toContain("KEY_PARITY");
  });
  it("PLACEHOLDER_MISMATCH {count} vs {n}", () => {
    const r = check(repo({ a: { x: "{count} ảnh" } }, { a: { x: "{n} photos" } }), config);
    expect(codes(r)).toContain("PLACEHOLDER_MISMATCH");
  });
  it("KEY_FORMAT for Edit.Basic and single-segment keys", () => {
    const r = check(repo({ Edit: { Basic: "x" } }, { Edit: { Basic: "x" } }), config);
    expect(codes(r)).toContain("KEY_FORMAT");
    const r2 = check(repo({ top: "x" }, { top: "x" }), config);
    expect(codes(r2)).toContain("KEY_FORMAT");
  });
  it("JSON_INVALID", () => {
    const r = check(repo("{ nope", { a: { b: "1" } }), config);
    expect(codes(r)).toContain("JSON_INVALID");
  });
  it("TODO_IN_BASE errors for vi but not en", () => {
    const r = check(repo({ a: { x: "@todo" } }, { a: { x: "@todo" } }), config);
    expect(r.filter((d) => d.code === "TODO_IN_BASE")).toHaveLength(1);
    expect(r.find((d) => d.code === "TODO_IN_BASE")?.level).toBe("error");
  });
  it("NFC_VIOLATION on decomposed Vietnamese", () => {
    const nfd = "Chû́";
    const r = check(repo({ a: { x: nfd } }, { a: { x: "x" } }), config);
    expect(codes(r)).toContain("NFC_VIOLATION");
  });
});

describe("TC-UNIT-FND-011 tooltip fields", () => {
  it("TOOLTIP_FIELD_MISSING (warn) when control lacks tooltip_long", () => {
    const l = { m: { t: { label: "L", tooltip_short: "s" } } };
    const r = check(repo(l, l), config);
    const d = r.find((x) => x.code === "TOOLTIP_FIELD_MISSING");
    expect(d?.level).toBe("warn");
  });
  it("TOOLTIP_TOO_LONG when tooltip_short > 80 chars (error)", () => {
    const l = { m: { t: ctl({ tooltip_short: "x".repeat(81) }) } };
    const d = check(repo(l, l), config).find((x) => x.code === "TOOLTIP_TOO_LONG");
    expect(d?.level).toBe("error");
    const ok = { m: { t: ctl({ tooltip_short: "x".repeat(80) }) } };
    expect(codes(check(repo(ok, ok), config))).not.toContain("TOOLTIP_TOO_LONG");
  });
  it("complete controls with optional fields pass", () => {
    const l = { m: { t: ctl({ guide_anchor: "a#b", shortcut: "Ctrl+Z" }) } };
    expect(check(repo(l, l), config).filter((d) => d.level === "error")).toEqual([]);
  });
});

describe("source usage scan", () => {
  const l = { app: { shell: { label: "x" } }, edit: { unused_key: "y" } };
  it("KEY_UNKNOWN for t('...') and data-help-key not in locale; known keys pass", () => {
    const src = {
      "ui/src/A.svelte": `<h1>{t("app.shell.label")}</h1><i data-help-key="nope.missing"></i>`,
    };
    const r = check(repo(l, l, src), config);
    const unk = r.filter((d) => d.code === "KEY_UNKNOWN");
    expect(unk).toHaveLength(1);
    expect(unk[0].message).toContain("nope.missing");
  });
  it("Paraglide m.app_shell_label() resolves to app.shell.label", () => {
    const r = check(repo(l, l, { "ui/src/B.ts": "m.app_shell_label(); m.ghost_key();" }), config);
    expect(r.filter((d) => d.code === "KEY_UNKNOWN").map((d) => d.message).join()).toContain("ghost_key");
    expect(r.filter((d) => d.code === "KEY_UNKNOWN")).toHaveLength(1);
  });
  it("KEY_UNUSED is a warning only; test files are ignored", () => {
    const r = check(repo(l, l, { "ui/src/x.test.ts": 't("nope.zzz")' }), config);
    expect(r.filter((d) => d.code === "KEY_UNUSED").every((d) => d.level === "warn")).toBe(true);
    expect(codes(r)).not.toContain("KEY_UNKNOWN");
  });
});

describe("TC-PERF-FND-003 performance", () => {
  it("5000 keys check in <= 5 s", () => {
    const big: Record<string, Record<string, string>> = {};
    for (let i = 0; i < 100; i++) {
      big[`mod${i}`] = {};
      for (let j = 0; j < 50; j++) big[`mod${i}`][`k${j}`] = `Giá trị ${i}-${j} {n}`;
    }
    const root = repo(big, big);
    const t0 = performance.now();
    const r = check(root, config);
    const dt = performance.now() - t0;
    expect(r.filter((d) => d.level === "error")).toEqual([]);
    expect(dt).toBeLessThan(5000);
  });
});
