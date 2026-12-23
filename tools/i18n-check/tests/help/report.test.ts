// TC-UNIT-HELP-013
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { coverage, toMarkdown } from "../../src/report.ts";

const dir = mkdtempSync(join(tmpdir(), "help-report-"));
afterAll(() => rmSync(dir, { recursive: true, force: true }));
for (const [loc, anchor] of [["vi", "a"], ["en", "other"]]) {
  mkdirSync(join(dir, loc));
  writeFileSync(join(dir, loc, "01-x.md"), `## T {#${anchor}}\n`);
}
const leaf = { label: "L", tooltip_short: "s", tooltip_long: "l", guide_anchor: "01-x#a" };
const tree = { edit: { basic: { full: leaf, bare: "text" } } };
const input = {
  locales: { vi: { file: "vi", tree, lines: new Map() }, en: { file: "en", tree, lines: new Map() } },
  uiKeys: ["edit.basic.full", "edit.basic.bare"],
  guideDirs: { vi: join(dir, "vi"), en: join(dir, "en") },
  mediaDir: join(dir, "media"),
  reviewed: {},
};

describe("help coverage report", () => {
  it("counts ratios over UI keys and lists missing keys by module", () => {
    const r = coverage(input, "S4");
    expect(r.totals).toEqual({ toolLeaves: 1, uiKeys: 2 });
    expect(r.byLocale.vi).toEqual({ complete4: 0.5, longStructured: 0, anchorValid: 0.5 });
    expect(r.byLocale.en.anchorValid).toBe(0);
    expect(r.byModule.edit.missing).toEqual(["edit.basic.bare"]);
    expect(r.pass).toBe(false);
    expect(toMarkdown(r)).toContain("edit.basic.bare");
  });

  it("passes at the sprint thresholds and tightens with the sprint", () => {
    const full = { ...input, uiKeys: ["edit.basic.full"], guideDirs: { vi: input.guideDirs.vi, en: input.guideDirs.vi } };
    expect(coverage(full, "S4").pass).toBe(true);
    expect(coverage(full, "S7").pass).toBe(false); // no media
  });

  it("rejects an unknown sprint", () => {
    expect(() => coverage(input, "S99")).toThrow(/S99/);
  });
});
