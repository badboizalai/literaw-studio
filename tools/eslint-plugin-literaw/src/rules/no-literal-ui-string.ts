// ESLint rule literaw/no-literal-ui-string (SPEC-F05 REQ-F05-09, plan §2.5, contracts/i18n-check-rules.md).
import type { Rule } from "eslint";

const UI_ATTRS = new Set(["title", "placeholder", "aria-label", "alt", "label"]);
const ALLOWLIST = new Set(["EV", "px", "MP", "ms", "K", "%", "×", "→", "·", "—"]);
const DIRECT_CALLS = new Set(["toast", "confirm"]);
const HAS_LETTER = /\p{L}/u;
const KEY_RE =
  /^(?:view|edit|retouch|effects|preset|context|library|batch|export|common)(?:\.[a-z][a-z0-9_]*){2,4}$/;
const IGNORED_FILE = /(?:\.(?:test|spec|stories)\.[^/\\]+|(?:^|[/\\])keys\.gen\.ts)$/;

interface AstNode {
  type: string;
  parent?: AstNode | null;
  value?: unknown;
  kind?: string;
  key?: { name?: string };
  name?: string;
  expression?: AstNode;
  quasis?: Array<{ value: { cooked?: string | null } }>;
  callee?: AstNode;
  object?: AstNode;
  property?: AstNode;
  computed?: boolean;
  arguments?: AstNode[];
}

function isAllowedText(raw: string): boolean {
  const text = raw.trim();
  if (!HAS_LETTER.test(text)) return true;
  if (ALLOWLIST.has(text)) return true;
  return KEY_RE.test(text);
}

function short(raw: string): string {
  const s = raw.trim();
  return s.length > 40 ? `${s.slice(0, 37)}...` : s;
}

function findDisallowed(expr: AstNode | undefined): string | null {
  if (!expr) return null;
  if (expr.type === "Literal" && typeof expr.value === "string") {
    return isAllowedText(expr.value) ? null : expr.value;
  }
  if (expr.type === "TemplateLiteral" && Array.isArray(expr.quasis)) {
    for (const q of expr.quasis) {
      const cooked = q.value.cooked ?? "";
      if (!isAllowedText(cooked)) return cooked;
    }
  }
  return null;
}

function callLabel(callee: AstNode | undefined): string | null {
  if (!callee) return null;
  if (callee.type === "Identifier" && typeof callee.name === "string" && DIRECT_CALLS.has(callee.name)) {
    return `${callee.name}()`;
  }
  if (
    callee.type === "MemberExpression" &&
    !callee.computed &&
    callee.object?.type === "Identifier" &&
    callee.object.name === "dialog" &&
    callee.property?.type === "Identifier" &&
    typeof callee.property.name === "string"
  ) {
    return `dialog.${callee.property.name}()`;
  }
  return null;
}

const rule: Rule.RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description: "Disallow literal user-visible UI strings; use i18n keys via t().",
    },
    schema: [],
    messages: {
      text: "Literal UI text '{{text}}' — use an i18n key via t().",
      attr: "Literal '{{name}}' attribute '{{text}}' — use an i18n key via t().",
      call: "Literal UI string '{{text}}' passed to {{callee}} — use an i18n key via t().",
    },
  },
  create(context) {
    if (IGNORED_FILE.test(context.filename)) return {};

    const reportArgs = (node: AstNode, label: string) => {
      for (const arg of node.arguments ?? []) {
        const bad = findDisallowed(arg);
        if (bad !== null) {
          context.report({
            node: arg as unknown as Rule.Node,
            messageId: "call",
            data: { callee: label, text: short(bad) },
          });
        }
      }
    };

    const listeners: Record<string, (node: AstNode) => void> = {
      SvelteText(node) {
        const parentType = node.parent?.type;
        if (parentType === "SvelteStyleElement" || parentType === "SvelteScriptElement") return;
        if (typeof node.value !== "string" || isAllowedText(node.value)) return;
        context.report({
          node: node as unknown as Rule.Node,
          messageId: "text",
          data: { text: short(node.value) },
        });
      },
      SvelteMustacheTag(node) {
        const parentType = node.parent?.type ?? "";
        if (node.kind !== "text" || parentType.endsWith("Attribute") || parentType.endsWith("Directive")) return;
        const bad = findDisallowed(node.expression);
        if (bad !== null) {
          context.report({
            node: node as unknown as Rule.Node,
            messageId: "text",
            data: { text: short(bad) },
          });
        }
      },
      SvelteAttribute(node) {
        const name = node.key?.name;
        if (typeof name !== "string" || !UI_ATTRS.has(name) || !Array.isArray(node.value)) return;
        for (const v of node.value as AstNode[]) {
          let bad: string | null = null;
          if (v.type === "SvelteLiteral" && typeof v.value === "string") {
            bad = isAllowedText(v.value) ? null : v.value;
          } else if (v.type === "SvelteMustacheTag") {
            bad = findDisallowed(v.expression);
          }
          if (bad !== null) {
            context.report({
              node: node as unknown as Rule.Node,
              messageId: "attr",
              data: { name, text: short(bad) },
            });
          }
        }
      },
      CallExpression(node) {
        const label = callLabel(node.callee);
        if (label) reportArgs(node, label);
      },
      NewExpression(node) {
        if (node.callee?.type === "Identifier" && node.callee.name === "LiteRawError") {
          reportArgs(node, "new LiteRawError()");
        }
      },
    };

    return listeners as unknown as Rule.RuleListener;
  },
};

export default rule;
