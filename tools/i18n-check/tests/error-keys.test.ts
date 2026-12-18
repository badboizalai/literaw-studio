// T-F04-11: TC-UNIT-IPC-004 — contract test that every ErrorCode has vi/en keys under common.error.*.
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, flatten, type Config } from "../src/check.ts";
import { checkErrorKeys, loadErrorCodes } from "../src/rules/error-keys.ts";

const config: Config = JSON.parse(readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"));
const REPO_ROOT = new URL("../../..", import.meta.url).pathname;
const CONTRACT_REL = "specs/features/SPEC-F04-typed-ipc/contracts/error-codes.json";

function repo(vi: unknown, en: unknown, extra: Record<string, string> = {}): string {
  const root = mkdtempSync(join(tmpdir(), "i18n-err-"));
  mkdirSync(join(root, "locales"));
  writeFileSync(join(root, "locales/vi.json"), JSON.stringify(vi, null, 2));
  writeFileSync(join(root, "locales/en.json"), JSON.stringify(en, null, 2));
  for (const [p, t] of Object.entries(extra)) {
    mkdirSync(join(root, p, ".."), { recursive: true });
    writeFileSync(join(root, p), t);
  }
  return root;
}

// TC-UNIT-IPC-004
describe("TC-UNIT-IPC-004 error-keys contract", () => {
  it("reports missing common.error.* keys in vi and en", () => {
    const codes = [
      { code: "E_UNKNOWN", messageKey: "common.error.unknown" },
      { code: "E_TIMEOUT", messageKey: "common.error.timeout" },
    ];
    const viMap = flatten({ common: { error: { unknown: "Lỗi không xác định." } } });
    const enMap = flatten({ common: { error: { unknown: "Unknown error." } } });

    const viViolations = checkErrorKeys("vi", viMap, codes);
    const enViolations = checkErrorKeys("en", enMap, codes);

    expect(viViolations).toEqual([
      { code: "E_TIMEOUT", messageKey: "common.error.timeout", locale: "vi", reason: "missing" },
    ]);
    expect(enViolations).toEqual([
      { code: "E_TIMEOUT", messageKey: "common.error.timeout", locale: "en", reason: "missing" },
    ]);
  });

  it("emits ERROR_KEY_MISSING via check() when a locale lacks an ErrorCode key", () => {
    const contract = JSON.stringify({
      version: "0.1.0",
      codes: [
        { code: "E_UNKNOWN", messageKey: "common.error.unknown" },
        { code: "E_TIMEOUT", messageKey: "common.error.timeout" },
      ],
    });
    const root = repo(
      { common: { error: { unknown: "Lỗi." } } },
      { common: { error: { unknown: "Error.", timeout: "Timed out." } } },
      { [CONTRACT_REL]: contract },
    );
    const diags = check(root, config).filter((d) => d.code === "ERROR_KEY_MISSING");
    expect(diags).toHaveLength(1);
    expect(diags[0].level).toBe("error");
    expect(diags[0].file).toBe("locales/vi.json");
    expect(diags[0].message).toContain("E_TIMEOUT");
    expect(diags[0].message).toContain("common.error.timeout");
  });

  it("real repo: every ErrorCode in error-codes.json has vi and en keys under common.error.*", () => {
    const codes = loadErrorCodes(join(REPO_ROOT, CONTRACT_REL));
    expect(codes).toBeDefined();
    expect(codes!.length).toBeGreaterThan(0);

    for (const c of codes!) {
      expect(c.messageKey).toMatch(/^common\.error\.[a-z0-9_]+$/);
    }

    const viMap = flatten(JSON.parse(readFileSync(join(REPO_ROOT, "locales/vi.json"), "utf8")));
    const enMap = flatten(JSON.parse(readFileSync(join(REPO_ROOT, "locales/en.json"), "utf8")));

    expect(checkErrorKeys("vi", viMap, codes!)).toEqual([]);
    expect(checkErrorKeys("en", enMap, codes!)).toEqual([]);

    const diags = check(REPO_ROOT, config).filter((d) => d.code === "ERROR_KEY_MISSING");
    expect(diags).toEqual([]);
  });
});
