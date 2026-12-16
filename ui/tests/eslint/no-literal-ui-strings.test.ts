// TC-UNIT-FND-012: ESLint rule no-literal-ui-strings (AC-F00-10).
import { RuleTester } from "eslint";
import svelteParser from "svelte-eslint-parser";
import { afterAll, describe, it } from "vitest";
import rule from "../../eslint-rules/no-literal-ui-strings.js";

RuleTester.describe = describe;
RuleTester.it = it;
// @ts-expect-error afterAll is supported at runtime but missing from the type declarations
RuleTester.afterAll = afterAll;

const tester = new RuleTester({ languageOptions: { parser: svelteParser } });

tester.run("no-literal-ui-strings", rule, {
  valid: [
    { code: "<button>{m.common_save()}</button>", filename: "A.svelte" },
    { code: "<button>{t('common.save')}</button>", filename: "A.svelte" },
    { code: '<div class="btn primary" data-testid="save-button" id="x"></div>', filename: "A.svelte" },
    { code: "<span>   \n  </span>", filename: "A.svelte" },
    { code: "<span>123 / 45 - (…)</span>", filename: "A.svelte" },
    { code: '<input placeholder={t("a.b")} />', filename: "A.svelte" },
    { code: '<img alt="" src="x.png" />', filename: "A.svelte" },
    { code: "<script>const label = 'Lưu';</script><p>{label}</p>", filename: "A.svelte" },
    { code: "<style>.a::after { content: 'Lưu'; }</style>", filename: "A.svelte" },
    { code: "<button>Lưu</button>", filename: "A.test.svelte" },
    { code: "<!-- i18n-ignore-next-line brand name -->\n<span>LiteRAW</span>", filename: "A.svelte" },
  ],
  invalid: [
    { code: "<button>Lưu</button>", filename: "A.svelte", errors: [{ messageId: "text" }] },
    { code: '<input placeholder="Tìm" />', filename: "A.svelte", errors: [{ messageId: "attr" }] },
    { code: '<button title="Hoàn tác" aria-label="Undo">{t("a.b")}</button>', filename: "A.svelte", errors: [{ messageId: "attr" }, { messageId: "attr" }] },
    { code: '<img src="a.png" alt="Ảnh chân dung" />', filename: "A.svelte", errors: [{ messageId: "attr" }] },
    { code: '<Slider label="Độ sáng" />', filename: "A.svelte", errors: [{ messageId: "attr" }] },
    { code: "<p>Hello <b>world</b></p>", filename: "A.svelte", errors: [{ messageId: "text" }, { messageId: "text" }] },
    { code: '<p>{"Lưu"}</p>', filename: "A.svelte", errors: [{ messageId: "text" }] },
    { code: '<button title={"Lưu"}>{t("a.b")}</button>', filename: "A.svelte", errors: [{ messageId: "attr" }] },
    { code: "<!-- i18n-ignore-next-line -->\n<span>LiteRAW</span>", filename: "A.svelte", errors: [{ messageId: "ignoreNeedsReason" }, { messageId: "text" }] },
  ],
});
