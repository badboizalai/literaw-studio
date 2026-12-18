// T-F05-04: TC-UNIT-I18N-008 (I18N-ORPHAN) & TC-UNIT-I18N-016 (I18N-GLOSSARY) + --report.
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, formatReport, type Config } from "../src/check.ts";
import { checkGlossary, loadGlossaryRules } from "../src/rules/glossary.ts";
import { scanOrphans } from "../src/rules/orphan.ts";

const config: Config = JSON.parse(readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"));
const REPO_ROOT = new URL("../../..", import.meta.url).pathname;

function repo(vi: unknown, en: unknown, extra: Record<string, string> = {}): string {
  const root = mkdtempSync(join(tmpdir(), "i18n-04-"));
  mkdirSync(join(root, "locales"));
  writeFileSync(join(root, "locales/vi.json"), JSON.stringify(vi, null, 2));
  writeFileSync(join(root, "locales/en.json"), JSON.stringify(en, null, 2));
  for (const [p, t] of Object.entries(extra)) {
    mkdirSync(join(root, p, ".."), { recursive: true });
    writeFileSync(join(root, p), t);
  }
  return root;
}

const ctl = (extra = {}) => ({
  label: "Phơi sáng",
  tooltip_short: "Độ sáng tổng thể",
  tooltip_long: "Điều chỉnh độ sáng tổng thể (Exposure).",
  guide_anchor: "03-chinh-sua-co-ban#phoi-sang",
  ...extra,
});

const find = (r: ReturnType<typeof check>, code: string) => r.filter((d) => d.code === code);

// TC-UNIT-I18N-008
describe("TC-UNIT-I18N-008 I18N-ORPHAN", () => {
  it("reports unreferenced keys as KEY_UNUSED (warn) with line numbers", () => {
    const vi = { common: { save: "Lưu", orphan_key: "Thừa" } };
    const en = { common: { save: "Save", orphan_key: "Unused" } };
    const root = repo(vi, en, { "ui/src/App.svelte": `<button>{t("common.save")}</button>` });
    const unused = find(check(root, config), "KEY_UNUSED");
    expect(unused).toHaveLength(1);
    expect(unused[0].level).toBe("warn");
    expect(unused[0].message).toContain("common.orphan_key");
    expect(unused[0].line).toBeGreaterThan(0);
  });

  it("resolves ToolKey references (use:help, data-help-key, literal registry) to all tool-leaf children", () => {
    const vi = {
      edit: {
        basic: {
          exposure: ctl(),
          contrast: ctl({ label: "Tương phản" }),
          highlights: ctl({ label: "Vùng sáng" }),
          orphan_tool: ctl({ label: "Thừa" }),
        },
      },
    };
    const src = {
      "ui/src/Panel.svelte": `<div use:help={'edit.basic.exposure'}></div><span data-help-key="edit.basic.contrast"></span>`,
      "ui/src/registry.ts": `export const TOOLS = [{ key: "edit.basic.highlights" }];`,
    };
    const root = repo(vi, vi, src);
    const diags = check(root, config);
    expect(find(diags, "KEY_UNKNOWN")).toEqual([]);
    const unused = find(diags, "KEY_UNUSED").map((d) => d.message);
    expect(unused).toHaveLength(4);
    expect(unused.every((m) => m.includes("edit.basic.orphan_tool."))).toBe(true);
  });

  it("ignores test files and generated i18n directory", () => {
    const known = new Set(["common.save", "common.cancel"]);
    const root = repo(
      { common: { save: "Lưu", cancel: "Hủy" } },
      { common: { save: "Save", cancel: "Cancel" } },
      {
        "ui/src/App.svelte": `{t("common.save")}`,
        "ui/src/App.test.ts": `t("common.cancel")`,
        "ui/src/lib/i18n/generated/messages.ts": `export const k = "common.cancel";`,
      },
    );
    const res = scanOrphans(root, known, new Set(), config.source);
    expect(res.orphans).toEqual(["common.cancel"]);
    expect(res.unknown).toEqual([]);
  });

  it("formatReport prints orphan and glossary sections for --report", () => {
    const vi = { common: { save: "Lưu", unused_one: "Chỉnh exposure ngay" } };
    const en = { common: { save: "Save", unused_one: "Adjust exposure now" } };
    const rules = JSON.stringify({
      forbid: [{ id: "GL-001", locale: "vi", pattern: "\\bexposure\\b", unless: "\\(Exposure\\)", preferred: "Phơi sáng" }],
    });
    const root = repo(vi, en, {
      "ui/src/App.svelte": `{t("common.save")}`,
      "locales/_glossary_rules.json": rules,
    });
    const cfg: Config = { ...config, glossary: { file: "locales/_glossary_rules.json", enforce: "warn" } };
    const diags = check(root, cfg);
    const text = formatReport(diags);
    expect(text).toContain("common.unused_one");
    expect(text).toContain("KEY_UNUSED");
    expect(text).toContain("GLOSSARY_VIOLATION");
  });
});

// TC-UNIT-I18N-016
describe("TC-UNIT-I18N-016 I18N-GLOSSARY", () => {
  const sampleRules = {
    forbid: [
      {
        id: "GL-001",
        locale: "vi",
        pattern: "\\bexposure\\b",
        unless: "\\(Exposure\\)",
        preferred: "Phơi sáng",
      },
    ],
  };

  it("warns on forbidden English term outside parentheses in vi, allows parenthetical form", () => {
    const vi = {
      edit: {
        basic: {
          ok: "Phơi sáng (Exposure) điều chỉnh độ sáng.",
          bad: "Chỉnh exposure cho ảnh sáng hơn.",
          mixed: "Phơi sáng (Exposure) tăng exposure quá mức.",
        },
      },
    };
    const en = {
      edit: {
        basic: {
          ok: "Exposure adjusts brightness.",
          bad: "Adjust exposure to brighten.",
          mixed: "Exposure raises exposure too much.",
        },
      },
    };
    const root = repo(vi, en, { "locales/_glossary_rules.json": JSON.stringify(sampleRules) });
    const cfg: Config = { ...config, glossary: { file: "locales/_glossary_rules.json", enforce: "warn" } };
    const hits = find(check(root, cfg), "GLOSSARY_VIOLATION");
    expect(hits).toHaveLength(2);
    expect(hits.every((d) => d.level === "warn" && d.file.endsWith("vi.json") && (d.line ?? 0) > 0)).toBe(true);
    const msgs = hits.map((d) => d.message).join("\n");
    expect(msgs).toContain("edit.basic.bad");
    expect(msgs).toContain("edit.basic.mixed");
    expect(msgs).toContain("Phơi sáng");
    expect(msgs).not.toContain("edit.basic.ok");
  });

  it("enforces error level at string freeze when glossary.enforce is 'error'", () => {
    const vi = { common: { tip: "Tăng exposure lên +1 EV." } };
    const en = { common: { tip: "Raise exposure by +1 EV." } };
    const root = repo(vi, en, { "locales/_glossary_rules.json": JSON.stringify(sampleRules) });
    const cfg: Config = { ...config, glossary: { file: "locales/_glossary_rules.json", enforce: "error" } };
    const hits = find(check(root, cfg), "GLOSSARY_VIOLATION");
    expect(hits).toHaveLength(1);
    expect(hits[0].level).toBe("error");
  });

  it("skips guide_anchor values and skips rule cleanly when rules file is absent", () => {
    const flat = new Map([["edit.basic.exposure.guide_anchor", "03-basic#exposure"]]);
    expect(checkGlossary("vi", flat, sampleRules)).toEqual([]);

    const root = repo({ common: { tip: "Tăng exposure." } }, { common: { tip: "Raise exposure." } });
    const cfg: Config = { ...config, glossary: { file: "locales/_glossary_rules.json", enforce: "warn" } };
    expect(find(check(root, cfg), "GLOSSARY_VIOLATION")).toEqual([]);
  });

  it("repo locales/_glossary_rules.json loads with >= 20 valid rules from 05_GLOSSARY.md", () => {
    const rules = loadGlossaryRules(join(REPO_ROOT, "locales/_glossary_rules.json"));
    expect(rules).toBeDefined();
    expect(rules!.forbid.length).toBeGreaterThanOrEqual(20);
    for (const r of rules!.forbid) {
      expect(() => new RegExp(r.pattern, r.flags ?? "i")).not.toThrow();
      if (r.unless) expect(() => new RegExp(r.unless!, "gi")).not.toThrow();
      expect(r.locale).toBeTruthy();
      expect(r.preferred).toBeTruthy();
    }
    const preferred = rules!.forbid.map((r) => r.preferred);
    for (const core of ["Phơi sáng", "Vùng sáng", "Vùng tối", "Điểm trắng", "Điểm đen"]) {
      expect(preferred).toContain(core);
    }
  });
});
