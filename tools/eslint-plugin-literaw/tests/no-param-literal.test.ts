// TC-UNIT-DEVUI-002: ESLint rule literaw/no-param-literal (SPEC-U03 REQ-U03-01, AC-U03-01, Q-U03-09).
import { Linter, RuleTester } from "eslint";
import svelte from "eslint-plugin-svelte";
import svelteParser from "svelte-eslint-parser";
import tseslint from "typescript-eslint";
import { afterAll, describe, expect, it } from "vitest";
import plugin from "../src/index.mjs";
import rule from "../src/rules/no-param-literal.ts";

RuleTester.describe = describe;
RuleTester.it = it;
// @ts-expect-error afterAll is supported at runtime but missing from the type declarations
RuleTester.afterAll = afterAll;

const svelteTester = new RuleTester({
  languageOptions: {
    parser: svelteParser,
    parserOptions: { parser: tseslint.parser },
  },
});

// TC-UNIT-DEVUI-002: literal numbers in min|max|step|default are rejected; descriptor spreads pass.
svelteTester.run("no-param-literal (.svelte)", rule, {
  valid: [
    { code: "<Slider {...desc} />", filename: "src/lib/develop/Panel.svelte" },
    { code: "<Slider min={desc.min} max={desc.max} step={desc.step} />", filename: "src/lib/develop/Panel.svelte" },
    { code: "<Slider min={MIN_EV} />", filename: "src/lib/develop/Panel.svelte" },
    { code: '<Slider label="Exposure" />', filename: "src/lib/develop/Panel.svelte" },
    { code: '<Slider min="abc" />', filename: "src/lib/develop/Panel.svelte" },
    { code: "<Slider value={0} />", filename: "src/lib/develop/Panel.svelte" },
    { code: "<Slider min={-5} />", filename: "src/App.test.svelte" },
    { code: "<Slider min={-5} />", filename: "src/lib/develop/Panel.stories.svelte" },
  ],
  invalid: [
    { code: "<Slider min={-5} />", filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
    { code: "<Slider max={100} />", filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
    { code: "<Slider step={0.01} />", filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
    { code: "<Slider default={0} />", filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
    { code: '<Slider min="0" />', filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
    { code: "<Slider min={+2} />", filename: "src/lib/develop/Panel.svelte", errors: [{ messageId: "paramLiteral" }] },
  ],
});

// TC-UNIT-DEVUI-002: plugin export and the rule registered under literaw/no-param-literal.
describe("literaw/no-param-literal plugin integration", () => {
  it("exports no-param-literal and reports literal min in develop code", () => {
    const linter = new Linter();
    const config = [
      ...svelte.configs["flat/recommended"],
      {
        files: ["**/*.svelte"],
        languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
        plugins: { literaw: plugin },
        rules: { "literaw/no-param-literal": "error" as const },
      },
    ];

    const messages = linter.verify("<Slider min={-5} />", config, "src/lib/develop/Panel.svelte");
    expect(messages.map((m) => m.ruleId)).toEqual(["literaw/no-param-literal"]);
    expect(linter.verify("<Slider {...desc} />", config, "src/lib/develop/Panel.svelte")).toEqual([]);
  });
});
