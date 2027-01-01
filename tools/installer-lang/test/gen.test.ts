import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { generate } from "../src/gen.ts";

// TC-UNIT-PKG-001
test("generates sorted hook identifiers and escapes NSIS syntax", () => {
  const installer = { running_app: 'Đóng "LiteRAW" ${DIR} $%TEMP% $\\n\r\nDòng 2\nDòng 3\rDòng 4', assoc: { prompt: "Mở tệp?" } };
  assert.deepEqual(generate(installer, "VIETNAMESE").trimEnd().split("\n").slice(1), [
    'LangString installer_assoc_prompt ${LANG_VIETNAMESE} "Mở tệp?"',
    'LangString installer_running_app ${LANG_VIETNAMESE} "Đóng $\\"LiteRAW$\\" $$${U+007B}DIR} $$${U+0025}TEMP% $$${U+005C}n$\\r$\\nDòng 2$\\nDòng 3$\\rDòng 4"',
  ]);
});

// TC-UNIT-PKG-001
test("rejects invalid leaves and colliding NSIS identifiers", () => {
  assert.throws(() => generate({ bad: 3 }, "ENGLISH"), /bad/);
  assert.throws(() => generate({ a_b: "one", a: { b: "two" } }, "ENGLISH"), /a_b/);
});

// TC-UNIT-PKG-001
test("emits all installer keys from the contract in both languages", () => {
  const required = [
    "assoc_context_menu", "assoc_progid_name", "assoc_prompt", "downgrade_warning",
    "lang_title", "portable_not_writable", "portable_readme", "running_app",
    "uninstall_remove_data_prompt", "webview2_failed", "webview2_missing_runtime",
  ].map((key) => "installer_" + key);
  for (const [locale, language] of [["vi", "VIETNAMESE"], ["en", "ENGLISH"]] as const) {
    const path = new URL(`../../../locales/${locale}.json`, import.meta.url);
    const { common } = JSON.parse(readFileSync(path, "utf8"));
    const output = generate(common.installer, language);
    const keys = Array.from(output.matchAll(/^LangString (\w+) /gm), ([, key]) => key);
    assert.deepEqual(keys, required);
  }
});
