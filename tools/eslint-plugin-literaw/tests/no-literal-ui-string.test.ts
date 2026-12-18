// TC-UNIT-I18N-014: ESLint rule literaw/no-literal-ui-string (SPEC-F05 REQ-F05-09, AC-F05-07).
import { Linter, RuleTester } from "eslint";
import svelte from "eslint-plugin-svelte";
import svelteParser from "svelte-eslint-parser";
import tseslint from "typescript-eslint";
import { afterAll, describe, expect, it } from "vitest";
import plugin from "../src/index.mjs";
import rule from "../src/rules/no-literal-ui-string.ts";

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

const tsTester = new RuleTester({
  languageOptions: {
    parser: tseslint.parser,
  },
});

// TC-UNIT-I18N-014: Svelte templates, attributes, runes, and allowlist.
svelteTester.run("no-literal-ui-string (.svelte)", rule, {
  valid: [
    { code: "<button>{t('common.button.save')}</button>", filename: "src/App.svelte" },
    { code: "<button>{m.common_button_save()}</button>", filename: "src/App.svelte" },
    { code: '<input placeholder={t("common.search.placeholder")} />', filename: "src/App.svelte" },
    { code: '<div class="btn primary" data-testid="save-btn" id="main"></div>', filename: "src/App.svelte" },
    { code: '<img alt="" src="photo.png" />', filename: "src/App.svelte" },
    { code: "<span>   \n  </span>", filename: "src/App.svelte" },
    { code: "<span>123 / 45 - (…)</span>", filename: "src/App.svelte" },
    { code: "<span>EV</span>", filename: "src/App.svelte" },
    { code: "<span>px</span>", filename: "src/App.svelte" },
    { code: "<span>MP</span>", filename: "src/App.svelte" },
    { code: "<span>ms</span>", filename: "src/App.svelte" },
    { code: "<span>K</span>", filename: "src/App.svelte" },
    { code: "<span>%</span>", filename: "src/App.svelte" },
    { code: "<span>× → · —</span>", filename: "src/App.svelte" },
    { code: "<span>{value} EV</span>", filename: "src/App.svelte" },
    { code: "<span>{`${value} px`}</span>", filename: "src/App.svelte" },
    { code: '<Slider label="edit.basic.exposure.label" />', filename: "src/App.svelte" },
    { code: '<button use:help={"edit.basic.exposure"}>{t("common.button.ok")}</button>', filename: "src/App.svelte" },
    { code: '<div style:color={"red"}></div>', filename: "src/App.svelte" },
    {
      code: '<script lang="ts">let count = $state(0); const label = $derived(t("common.button.save"));</script><p>{label} {count}</p>',
      filename: "src/App.svelte",
    },
    { code: "<style>.a::after { content: 'Save'; }</style>", filename: "src/App.svelte" },
    { code: "<button>Save</button>", filename: "src/App.test.svelte" },
    { code: "<button>Save</button>", filename: "src/App.stories.svelte" },
  ],
  invalid: [
    { code: "<button>Lưu</button>", filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    { code: "<button>Save</button>", filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    { code: '<button title="Save">{t("common.button.save")}</button>', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: '<input placeholder="Tìm kiếm" />', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: '<button aria-label="Undo">{t("common.button.undo")}</button>', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: '<img src="a.png" alt="Portrait photo" />', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: '<Slider label="Exposure" />', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: "<p>Hello <b>world</b></p>", filename: "src/App.svelte", errors: [{ messageId: "text" }, { messageId: "text" }] },
    { code: '<p>{"Hardcoded"}</p>', filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    { code: "<p>{`Saved ${n} files`}</p>", filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    { code: '<button title={"Cancel"}>{t("common.button.cancel")}</button>', filename: "src/App.svelte", errors: [{ messageId: "attr" }] },
    { code: "{#snippet badge()}New{/snippet}", filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    { code: "<span>file.txt</span>", filename: "src/App.svelte", errors: [{ messageId: "text" }] },
    {
      code: '<script lang="ts">toast("Saved!");</script>',
      filename: "src/App.svelte",
      errors: [{ messageId: "call" }],
    },
  ],
});

// TC-UNIT-I18N-014: TypeScript UI files (toast, confirm, dialog.*, new LiteRawError).
tsTester.run("no-literal-ui-string (.ts)", rule, {
  valid: [
    { code: 'toast(t("common.toast.saved"));', filename: "src/lib/notify.ts" },
    { code: 'toast("common.toast.saved");', filename: "src/lib/notify.ts" },
    { code: 'confirm(t("common.dialog.confirm_delete"));', filename: "src/lib/notify.ts" },
    { code: 'dialog.open(t("common.dialog.open_folder"));', filename: "src/lib/notify.ts" },
    { code: 'new LiteRawError(ipcError);', filename: "src/lib/ipc.ts" },
    { code: 'new LiteRawError("common.error.raw_decode");', filename: "src/lib/ipc.ts" },
    { code: 'new LiteRawError(t("common.error.raw_decode"));', filename: "src/lib/ipc.ts" },
    { code: 'throw new Error("#app not found");', filename: "src/main.ts" },
    { code: 'console.log("debug info");', filename: "src/lib/debug.ts" },
    { code: 'toast.dismiss("toast-1");', filename: "src/lib/notify.ts" },
    { code: 'toast("Saved!");', filename: "src/lib/notify.test.ts" },
    { code: 'toast("Saved!");', filename: "src/lib/notify.spec.ts" },
    { code: 'toast("Saved!");', filename: "src/lib/notify.stories.ts" },
    { code: 'toast("Saved!");', filename: "src/lib/i18n/keys.gen.ts" },
    { code: 'toast("Saved!");', filename: "src\\lib\\i18n\\keys.gen.ts" },
  ],
  invalid: [
    { code: 'toast("Saved successfully");', filename: "src/lib/notify.ts", errors: [{ messageId: "call" }] },
    { code: "toast(`Exported ${count} photos`);", filename: "src/lib/notify.ts", errors: [{ messageId: "call" }] },
    { code: 'confirm("Delete this photo?");', filename: "src/lib/notify.ts", errors: [{ messageId: "call" }] },
    { code: 'dialog.message("Operation failed");', filename: "src/lib/notify.ts", errors: [{ messageId: "call" }] },
    { code: 'dialog.ask("Overwrite file?");', filename: "src/lib/notify.ts", errors: [{ messageId: "call" }] },
    { code: 'new LiteRawError("Cannot decode RAW");', filename: "src/lib/ipc.ts", errors: [{ messageId: "call" }] },
    { code: "new LiteRawError(`Missing ${file}`);", filename: "src/lib/ipc.ts", errors: [{ messageId: "call" }] },
  ],
});

// TC-UNIT-I18N-014: Plugin export and standard eslint-disable-next-line suppression.
describe("literaw plugin integration", () => {
  it("allows eslint-disable-next-line literaw/no-literal-ui-string -- reason", () => {
    const linter = new Linter();
    const config = [
      ...svelte.configs["flat/recommended"],
      {
        files: ["**/*.svelte"],
        languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
        plugins: { literaw: plugin },
        rules: { "literaw/no-literal-ui-string": "error" as const },
      },
      {
        files: ["**/*.ts"],
        languageOptions: { parser: tseslint.parser },
        plugins: { literaw: plugin },
        rules: { "literaw/no-literal-ui-string": "error" as const },
      },
    ];
    const unsuppressed = linter.verify("<span>LiteRAW</span>", config, "src/Brand.svelte");
    expect(unsuppressed.map((m) => m.ruleId)).toEqual(["literaw/no-literal-ui-string"]);

    const svelteMsgs = linter.verify(
      "<!-- eslint-disable-next-line literaw/no-literal-ui-string -- brand name -->\n<span>LiteRAW</span>",
      config,
      "src/Brand.svelte",
    );
    expect(svelteMsgs).toEqual([]);

    const tsMsgs = linter.verify(
      '// eslint-disable-next-line literaw/no-literal-ui-string -- diagnostic\ntoast("OK");',
      config,
      "src/diag.ts",
    );
    expect(tsMsgs).toEqual([]);
  });
});
