// TC-UNIT-I18N-014 (SRC-DIACRITIC): scan .rs/.ts/.svelte for Vietnamese diacritics (SPEC-F05 REQ-F05-10, AC-F05-07).
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { check, type Config } from "../src/check.ts";
import { scanSourceDiacritics } from "../src/rules/source-diacritic.ts";

const config: Config = JSON.parse(
  readFileSync(new URL("../i18n-check.config.json", import.meta.url), "utf8"),
);

function makeTree(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), "src-diacritic-"));
  for (const [rel, content] of Object.entries(files)) {
    mkdirSync(join(root, rel, ".."), { recursive: true });
    writeFileSync(join(root, rel), content);
  }
  return root;
}

describe("TC-UNIT-I18N-014 SRC-DIACRITIC", () => {
  it("flags Vietnamese diacritics in .rs, .ts, and .svelte with exact line numbers", () => {
    const root = makeTree({
      "crates/literaw-core/src/lib.rs": 'pub fn load() -> &\'static str {\n    "Không đọc được"\n}\n',
      "ui/src/lib/notify.ts": 'export const msg = "Lỗi kết nối";\n',
      "ui/src/App.svelte": "<main>\n  <button>Lưu</button>\n</main>\n",
    });

    const findings = scanSourceDiacritics(root);
    expect(findings.map((f) => `${f.file}:${f.line}`)).toEqual([
      "crates/literaw-core/src/lib.rs:2",
      "ui/src/App.svelte:2",
      "ui/src/lib/notify.ts:1",
    ]);
  });

  it("flags NFD-decomposed Vietnamese and đ/Đ", () => {
    const root = makeTree({
      "ui/src/nfd.ts": 'export const a = "Chu\u031b\u0301";\nexport const b = "đường";\n',
    });

    const findings = scanSourceDiacritics(root);
    expect(findings.map((f) => f.line)).toEqual([1, 2]);
  });

  it("does not false-positive on math, Greek, or UI symbols", () => {
    const root = makeTree({
      "crates/literaw-color/src/cat.rs":
        "// 3×3 matrix, ΔE2000 ≤ 0.01, γ = 2.4, ρ = M · XYZ, s→d, §2 — ok\n",
      "ui/src/lib/units.ts": 'export const UNITS = ["EV", "px", "MP", "ms", "K", "%", "×", "→", "·", "—"];\n',
    });

    expect(scanSourceDiacritics(root)).toEqual([]);
  });

  it("ignores locales/, docs/, specs/, fixtures/, tests/, *.test.*, *.spec.*, *.stories.*, and non-source files", () => {
    const root = makeTree({
      "locales/vi.json": '{"common": {"save": "Lưu"}}',
      "docs/notes.ts": 'const x = "Tiếng Việt";',
      "specs/features/SPEC-F05/contracts/api.ts": '// Hợp đồng tiếng Việt\n',
      "ui/src/fixtures/sample.ts": 'export const s = "Mẫu thử";',
      "crates/literaw-telemetry/tests/redact.rs": 'let s = "Chị Lan";',
      "ui/src/App.test.ts": 'expect("Lưu").toBeTruthy();',
      "ui/src/App.spec.svelte": "<button>Lưu</button>",
      "ui/src/App.stories.svelte": "<button>Lưu</button>",
      "README.md": "Hướng dẫn sử dụng",
    });

    expect(scanSourceDiacritics(root)).toEqual([]);
  });

  it("integrates with check() when scanSource option is enabled", () => {
    const root = makeTree({
      "locales/vi.json": JSON.stringify({ common: { save: "Lưu" } }),
      "locales/en.json": JSON.stringify({ common: { save: "Save" } }),
      "locales/_meta.json": JSON.stringify({
        vi: { name: "Tiếng Việt", intl: "vi-VN", dir: "ltr", release: true },
        en: { name: "English", intl: "en-US", dir: "ltr", release: true },
      }),
      "crates/literaw-core/src/err.rs": 'const ERR: &str = "Không đọc được";\n',
    });

    const withoutScan = check(root, config);
    expect(withoutScan.filter((d) => d.code === "SRC_DIACRITIC")).toEqual([]);

    const withScan = check(root, config, { scanSource: true });
    const srcDiags = withScan.filter((d) => d.code === "SRC_DIACRITIC");
    expect(srcDiags).toHaveLength(1);
    expect(srcDiags[0]).toMatchObject({
      code: "SRC_DIACRITIC",
      level: "error",
      file: "crates/literaw-core/src/err.rs",
      line: 1,
    });
  });
});
