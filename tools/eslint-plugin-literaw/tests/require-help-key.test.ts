// TC-UNIT-I18N-015: ESLint rule literaw/require-help-key (SPEC-F05 REQ-F05-11, AC-F05-08).
import { Linter, RuleTester } from "eslint";
import svelte from "eslint-plugin-svelte";
import svelteParser from "svelte-eslint-parser";
import tseslint from "typescript-eslint";
import { afterAll, describe, expect, it } from "vitest";
import plugin from "../src/index.mjs";
import rule from "../src/rules/require-help-key.ts";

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

// TC-UNIT-I18N-015: Interactive HTML elements, ARIA roles, components, and HelpTip/use:help/data-help-key.
svelteTester.run("require-help-key (.svelte)", rule, {
  valid: [
    { code: '<button data-help-key="edit.basic.exposure">{t("common.button.ok")}</button>', filename: "src/App.svelte" },
    { code: '<button data-help-key={helpKey}>{t("common.button.ok")}</button>', filename: "src/App.svelte" },
    { code: '<button use:help={"edit.basic.exposure"}>{t("common.button.ok")}</button>', filename: "src/App.svelte" },
    { code: '<button use:help={{ key: "edit.mode.oneclick" }}>{t("common.button.ok")}</button>', filename: "src/App.svelte" },
    { code: '<HelpTip key="edit.basic.exposure"><button>{t("common.button.ok")}</button></HelpTip>', filename: "src/App.svelte" },
    { code: '<HelpTip key={toolKey}><Slider /></HelpTip>', filename: "src/App.svelte" },
    { code: '<input type="text" data-help-key="edit.basic.exposure" />', filename: "src/App.svelte" },
    { code: '<input type="hidden" name="csrf" />', filename: "src/App.svelte" },
    { code: '<select use:help={"edit.basic.wb"}></select>', filename: "src/App.svelte" },
    { code: '<textarea data-help-key="export.file.naming"></textarea>', filename: "src/App.svelte" },
    { code: '<div role="slider" data-help-key="edit.basic.exposure"></div>', filename: "src/App.svelte" },
    { code: '<div role="menuitem" use:help={"common.menu.open"}></div>', filename: "src/App.svelte" },
    { code: '<li role="tab" data-help-key="view.mode.grid"></li>', filename: "src/App.svelte" },
    { code: '<div role="switch" data-help-key="edit.tone.enable"></div>', filename: "src/App.svelte" },
    { code: '<span role="checkbox" use:help={"export.meta.strip"}></span>', filename: "src/App.svelte" },
    { code: '<Slider data-help-key="edit.basic.exposure" />', filename: "src/App.svelte" },
    { code: '<IconButton use:help={"view.zoom.fit"} />', filename: "src/App.svelte" },
    { code: '<Toggle data-help-key="edit.basic.auto" />', filename: "src/App.svelte" },
    { code: '<Select data-help-key="export.format.type" />', filename: "src/App.svelte" },
    { code: '<Segmented data-help-key="view.compare.mode" />', filename: "src/App.svelte" },
    { code: '<div><span>{t("common.shell.placeholder.label")}</span></div>', filename: "src/App.svelte" },
    { code: '<div role="presentation"></div>', filename: "src/App.svelte" },
    { code: '<Panel><Card /></Panel>', filename: "src/App.svelte" },
    { code: '<button>{t("common.button.ok")}</button>', filename: "src/App.test.svelte" },
    { code: '<Slider />', filename: "src/App.stories.svelte" },
  ],
  invalid: [
    { code: '<button onclick={save}>{t("common.button.save")}</button>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<input type="range" />', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<input />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<select></select>", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<textarea></textarea>", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<div role="slider"></div>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<div role="menuitem"></div>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<li role="tab"></li>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<div role="switch"></div>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<div role="checkbox"></div>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<Slider />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<IconButton />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<Toggle />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<Select />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: "<Segmented />", filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<button data-help-key="">{t("common.button.ok")}</button>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<button data-help-key>{t("common.button.ok")}</button>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<button use:help>{t("common.button.ok")}</button>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<button use:help={""}>{t("common.button.ok")}</button>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<HelpTip><button>{t("common.button.ok")}</button></HelpTip>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    { code: '<HelpTip key=""><button>{t("common.button.ok")}</button></HelpTip>', filename: "src/App.svelte", errors: [{ messageId: "missingHelpKey" }] },
    {
      code: '<HelpTip key="edit.basic.exposure"><div><button>{t("common.button.ok")}</button></div></HelpTip>',
      filename: "src/App.svelte",
      errors: [{ messageId: "missingHelpKey" }],
    },
  ],
});

// TC-UNIT-I18N-015: Plugin export and eslint-disable-next-line suppression.
describe("literaw/require-help-key plugin integration", () => {
  it("exports require-help-key and allows eslint-disable-next-line with reason", () => {
    const linter = new Linter();
    const config = [
      ...svelte.configs["flat/recommended"],
      {
        files: ["**/*.svelte"],
        languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
        plugins: { literaw: plugin },
        rules: { "literaw/require-help-key": "error" as const },
      },
    ];

    const unsuppressed = linter.verify('<button>{t("common.button.ok")}</button>', config, "src/Btn.svelte");
    expect(unsuppressed.map((m) => m.ruleId)).toEqual(["literaw/require-help-key"]);

    const suppressed = linter.verify(
      '<!-- eslint-disable-next-line literaw/require-help-key -- dialog backdrop close -->\n<button>{t("common.button.ok")}</button>',
      config,
      "src/Btn.svelte",
    );
    expect(suppressed).toEqual([]);
  });
});
