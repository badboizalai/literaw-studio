// Local ESLint rule: no literal user-visible strings in Svelte templates (REQ-F00-13, Constitution 5.1).
// Works on `.svelte` through svelte-eslint-parser. Exceptions: *.test.*, *.stories.*, and a preceding
// `<!-- i18n-ignore-next-line <reason> -->` comment (reason required).

const ATTRS = new Set(["title", "aria-label", "placeholder", "alt", "label"]);
const HAS_LETTER = /\p{L}/u;
const IGNORE = /^\s*i18n-ignore-next-line(?:\s+(.+?))?\s*$/;

/** @type {import("eslint").Rule.RuleModule} */
export default {
  meta: {
    type: "problem",
    docs: { description: "Disallow literal UI strings; use i18n keys (Constitution 5.1)." },
    schema: [],
    messages: {
      text: "Literal UI text '{{text}}' — use an i18n key (m.* / t()).",
      attr: "Literal '{{name}}' attribute '{{text}}' — use an i18n key (m.* / t()).",
      ignoreNeedsReason: "i18n-ignore-next-line requires a reason.",
    },
  },
  create(context) {
    const filename = context.filename ?? context.getFilename();
    if (/\.(test|spec|stories)\.[^/]*$/.test(filename)) return {};
    /** @type {Set<number>} lines (1-based) on which findings are suppressed */
    const ignored = new Set();

    const isIgnored = (node) => ignored.has(node.loc.start.line);
    const short = (s) => (s.length > 40 ? `${s.slice(0, 37)}...` : s);

    function literalOf(expr) {
      if (expr?.type === "Literal" && typeof expr.value === "string") return expr.value;
      if (expr?.type === "TemplateLiteral" && expr.expressions.length === 0) return expr.quasis[0].value.cooked ?? "";
      return null;
    }

    return {
      SvelteHTMLComment(node) {
        const m = IGNORE.exec(node.value);
        if (!m) return;
        if (!m[1]) context.report({ node, messageId: "ignoreNeedsReason" });
        else ignored.add(node.loc.end.line + 1);
      },
      SvelteText(node) {
        const text = node.value.trim();
        if (!HAS_LETTER.test(text) || isIgnored(node)) return;
        // Skip raw text inside <script>/<style>.
        const parent = node.parent;
        if (parent?.type === "SvelteStyleElement" || parent?.type === "SvelteScriptElement") return;
        context.report({ node, messageId: "text", data: { text: short(text) } });
      },
      SvelteMustacheTag(node) {
        if (node.kind !== "text" || node.parent?.type === "SvelteAttribute") return;
        const lit = literalOf(node.expression);
        if (lit !== null && HAS_LETTER.test(lit) && !isIgnored(node)) {
          context.report({ node, messageId: "text", data: { text: short(lit) } });
        }
      },
      SvelteAttribute(node) {
        const name = node.key?.name;
        if (typeof name !== "string" || !ATTRS.has(name)) return;
        for (const v of node.value) {
          let lit = null;
          if (v.type === "SvelteLiteral") lit = v.value;
          else if (v.type === "SvelteMustacheTag") lit = literalOf(v.expression);
          if (lit !== null && HAS_LETTER.test(lit) && !isIgnored(node)) {
            context.report({ node, messageId: "attr", data: { name, text: short(lit) } });
          }
        }
      },
    };
  },
};
