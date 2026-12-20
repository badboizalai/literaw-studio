// ESLint rule literaw/no-param-literal (SPEC-U03 REQ-U03-01, AC-U03-01, Q-U03-09; CHG-0022).
import type { Rule } from "eslint";

const PARAM_PROPS = new Set(["min", "max", "step", "default"]);
const IGNORED_FILE = /(?:\.(?:test|spec|stories)\.[^/\\]+|(?:^|[/\\])keys\.gen\.ts)$/;
const NUMERIC_TEXT = /^[+-]?(?:\d+\.?\d*|\.\d+)$/;

interface AstNode {
  type: string;
  value?: unknown;
  operator?: string;
  argument?: AstNode;
  expression?: AstNode | null;
  key?: { name?: string | { name?: string } };
  startTag?: { attributes?: AstNode[] };
}

function attrKeyName(attr: AstNode): string | null {
  const k = attr.key?.name;
  if (typeof k === "string") return k;
  if (k && typeof k === "object" && typeof k.name === "string") return k.name;
  return null;
}

// True for `5`, `-5`, `+2`, `0.01` in `{...}` or as static text; false for identifiers and member expressions.
function isNumericLiteral(node: AstNode | null | undefined): boolean {
  if (!node) return false;
  if (node.type === "Literal") return typeof node.value === "number";
  if (node.type === "UnaryExpression" && (node.operator === "-" || node.operator === "+")) {
    return isNumericLiteral(node.argument);
  }
  return false;
}

function hasLiteralValue(attr: AstNode): boolean {
  const value = attr.value;
  if (!Array.isArray(value) || value.length !== 1) return false;
  const v = value[0] as AstNode;
  if (v.type === "SvelteLiteral") return typeof v.value === "string" && NUMERIC_TEXT.test(v.value.trim());
  if (v.type === "SvelteMustacheTag") return isNumericLiteral(v.expression);
  return false;
}

const rule: Rule.RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description: "Forbid numeric literals in min/max/step/default props of Develop controls; use the param descriptor.",
    },
    schema: [],
    messages: {
      paramLiteral:
        "Prop {{prop}} must come from the parameter descriptor (catalog), not a numeric literal (literaw/no-param-literal).",
    },
  },
  create(context) {
    if (IGNORED_FILE.test(context.filename)) return {};

    const listeners: Record<string, (node: AstNode) => void> = {
      SvelteElement(node) {
        for (const attr of node.startTag?.attributes ?? []) {
          if (attr.type !== "SvelteAttribute") continue;
          const prop = attrKeyName(attr);
          if (!prop || !PARAM_PROPS.has(prop) || !hasLiteralValue(attr)) continue;
          context.report({
            node: attr as unknown as Rule.Node,
            messageId: "paramLiteral",
            data: { prop },
          });
        }
      },
    };

    return listeners as unknown as Rule.RuleListener;
  },
};

export default rule;
