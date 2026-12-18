// TC-UNIT-PARAM-002: x-literaw.i18n of params.schema.json exists in vi/en; null keys are listed in path-to-node.md §3.
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, flatten, type Config } from "../src/check.ts";
import { checkParamKeys, collectParamLeaves, expandBraces, parsePendingPaths } from "../src/rules/params-keys.ts";

const config: Config = JSON.parse(readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"));
const REPO_ROOT = new URL("../../..", import.meta.url).pathname;
const SCHEMA_REL = "specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json";
const PENDING_REL = "specs/features/SPEC-P02-processing-graph-params/contracts/path-to-node.md";

const PENDING_MD = `# doc
## 2. Khác
| \`/not/this\` | \`x\` |
## 3. Key i18n còn thiếu
| Path | Key đề xuất |
|---|---|
| \`/wb/mode\` | \`edit.basic.wb_mode\` |
| \`/geometry/perspective/{v,h}\` | \`edit.crop.perspective_v\`, \`…_h\` |
## 4. Tiếp
| \`/after/section\` | \`y\` |
`;

function repo(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), "i18n-param-"));
  for (const [p, t] of Object.entries(files)) {
    mkdirSync(join(root, p, ".."), { recursive: true });
    writeFileSync(join(root, p), t);
  }
  return root;
}

const schema = {
  properties: {
    wb: {
      properties: {
        mode: { "x-literaw": { i18n: null } },
        temp: { "x-literaw": { i18n: "edit.basic.temp" } },
      },
    },
    geometry: { properties: { crop: { properties: { x: { "x-literaw": { i18n: null } } } } } },
  },
  $defs: { wheel: { properties: { h: { "x-literaw": { i18n: null } } } } },
};

describe("TC-UNIT-PARAM-002 params i18n keys", () => {
  it("collects leaves with schema paths normalised (no /properties segments)", () => {
    expect(collectParamLeaves(schema)).toEqual([
      { path: "/wb/mode", i18n: null },
      { path: "/wb/temp", i18n: "edit.basic.temp" },
      { path: "/geometry/crop/x", i18n: null },
      { path: "/$defs/wheel/h", i18n: null },
    ]);
  });

  it("expands brace groups and reads only the §3 table", () => {
    expect(expandBraces("/geometry/perspective/{v,h}")).toEqual(["/geometry/perspective/v", "/geometry/perspective/h"]);
    expect(parsePendingPaths(PENDING_MD)).toEqual([
      "/wb/mode",
      "/geometry/perspective/v",
      "/geometry/perspective/h",
    ]);
  });

  it("reports a key missing in one locale as PARAM_I18N_MISSING", () => {
    const leaves = [{ path: "/wb/temp", i18n: "edit.basic.temp" }];
    const issues = checkParamKeys(
      leaves,
      { vi: flatten({ edit: { basic: { temp: "Nhiệt độ" } } }), en: flatten({ edit: { basic: {} } }) },
      new Set(),
      new Set(),
    );
    expect(issues.map((i) => [i.code, i.locale])).toEqual([["PARAM_I18N_MISSING", "en"]]);
  });

  it("classifies null leaves: pending -> PENDING, noControl -> skipped, otherwise UNLISTED", () => {
    const leaves = [
      { path: "/wb/mode", i18n: null },
      { path: "/geometry/crop/x", i18n: null },
      { path: "/tone/method", i18n: null },
    ];
    const issues = checkParamKeys(leaves, {}, new Set(["/wb/mode"]), new Set(["/geometry/crop/x"]));
    expect(issues.map((i) => [i.code, i.path])).toEqual([
      ["PARAM_I18N_PENDING", "/wb/mode"],
      ["PARAM_I18N_UNLISTED", "/tone/method"],
    ]);
  });

  it("check() emits PARAM_I18N_* from a fixture repo with the configured schema and pending doc", () => {
    const root = repo({
      "locales/vi.json": JSON.stringify({ edit: { basic: { temp: "Nhiệt độ" } } }),
      "locales/en.json": JSON.stringify({ edit: { basic: { temp: "Temperature" } } }),
      "schema.json": JSON.stringify({
        properties: {
          wb: { properties: { mode: { "x-literaw": { i18n: null } } } },
          tone: { properties: { method: { "x-literaw": { i18n: null } } } },
          a: { "x-literaw": { i18n: "edit.basic.nope" } },
        },
      }),
      "pending.md": PENDING_MD,
    });
    const cfg: Config = {
      ...config,
      paramsI18n: { schema: "schema.json", pendingDoc: "pending.md", noControl: [], enforce: "warn" },
    };
    const diags = check(root, cfg).filter((d) => d.code.startsWith("PARAM_I18N_"));
    expect(diags.map((d) => [d.code, d.level])).toEqual([
      ["PARAM_I18N_PENDING", "warn"],
      ["PARAM_I18N_UNLISTED", "error"],
      ["PARAM_I18N_MISSING", "warn"],
      ["PARAM_I18N_MISSING", "warn"],
    ]);
  });

  it("real repo: no unlisted null i18n leaves and no error-level PARAM_I18N findings", () => {
    const schemaLeaves = collectParamLeaves(JSON.parse(readFileSync(join(REPO_ROOT, SCHEMA_REL), "utf8")));
    const pending = new Set(parsePendingPaths(readFileSync(join(REPO_ROOT, PENDING_REL), "utf8")));
    expect(pending.size).toBeGreaterThan(0);
    const diags = check(REPO_ROOT, config).filter((d) => d.code.startsWith("PARAM_I18N_"));
    expect(diags.filter((d) => d.code === "PARAM_I18N_UNLISTED")).toEqual([]);
    expect(diags.filter((d) => d.level === "error")).toEqual([]);
    expect(schemaLeaves.length).toBeGreaterThan(0);
  });
});
