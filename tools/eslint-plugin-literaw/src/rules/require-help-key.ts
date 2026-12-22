// ESLint rule literaw/require-help-key (SPEC-F05 REQ-F05-11, plan §2.5, contracts/i18n-check-rules.md).
import type { Rule } from "eslint";
import { appendFileSync } from "node:fs";

const INTERACTIVE_HTML = new Set(["button", "input", "select", "textarea"]);
const INTERACTIVE_ROLES = new Set(["slider", "menuitem", "tab", "switch", "checkbox"]);
const INTERACTIVE_COMPONENTS = new Set(["Slider", "IconButton", "Toggle", "Select", "Segmented"]);
const IGNORED_FILE = /(?:\.(?:test|spec|stories)\.[^/\\]+|(?:^|[/\\])keys\.gen\.ts)$/;

interface AstNode {
  type: string;
  parent?: AstNode | null;
  kind?: string;
  name?: { type?: string; name?: string; property?: { name?: string } };
  startTag?: { attributes?: AstNode[] };
  key?: { name?: string | { name?: string } };
  value?: unknown;
  expression?: AstNode | null;
}

function elementName(node: AstNode): string | null {
  const n = node.name;
  if (!n) return null;
  if (typeof n.name === "string") return n.name;
  if (n.type === "MemberExpression" && typeof n.property?.name === "string") return n.property.name;
  return null;
}

function attrKeyName(attr: AstNode): string | null {
  const k = attr.key?.name;
  if (typeof k === "string") return k;
  if (k && typeof k === "object" && typeof k.name === "string") return k.name;
  return null;
}

function staticAttrString(attr: AstNode): string | null {
  if (!Array.isArray(attr.value) || attr.value.length !== 1) return null;
  const v = attr.value[0] as AstNode;
  if (v.type === "SvelteLiteral" && typeof v.value === "string") return v.value;
  if (v.type === "SvelteMustacheTag" && v.expression?.type === "Literal" && typeof v.expression.value === "string") {
    return v.expression.value;
  }
  return null;
}

function hasNonEmptyExpr(expr: AstNode | null | undefined): boolean {
  if (!expr) return false;
  if (expr.type === "Literal") {
    if (typeof expr.value === "string") return expr.value.trim().length > 0;
    return expr.value !== null && expr.value !== undefined;
  }
  if (expr.type === "Identifier" && (expr as { name?: string }).name === "undefined") return false;
  return true;
}

function hasNonEmptyAttr(attrs: AstNode[], name: string): boolean {
  for (const attr of attrs) {
    if (attr.type !== "SvelteAttribute" || attrKeyName(attr) !== name) continue;
    if (!Array.isArray(attr.value) || attr.value.length === 0) continue;
    for (const v of attr.value as AstNode[]) {
      if (v.type === "SvelteLiteral" && typeof v.value === "string" && v.value.trim().length > 0) return true;
      if (v.type === "SvelteMustacheTag" && hasNonEmptyExpr(v.expression)) return true;
    }
  }
  return false;
}

/** Literal tool keys written on one element (SPEC-U05 REQ-U05-14); dynamic ones come from the registry dump. */
function literalKeys(node: AstNode): string[] {
  const keys: unknown[] = [];
  for (const attr of node.startTag?.attributes ?? []) {
    const name = attrKeyName(attr);
    if (attr.type === "SvelteAttribute") {
      const isHelpTipKey = name === "key" && elementName(node) === "HelpTip";
      if (name === "data-help-key" || name === "helpKey" || isHelpTipKey) keys.push(staticAttrString(attr));
    } else if (attr.type === "SvelteDirective" && attr.kind === "Action" && name === "help") {
      let value = attr.expression;
      if (value?.type === "ObjectExpression") {
        const props = (value as { properties?: AstNode[] }).properties ?? [];
        value = props.find((p) => (p.key as { name?: string } | undefined)?.name === "key")?.value as AstNode;
      }
      if (value?.type === "Literal") keys.push(value.value);
    }
  }
  return keys.filter((k): k is string => typeof k === "string" && k.trim().length > 0);
}

function hasUseHelp(attrs: AstNode[]): boolean {
  for (const attr of attrs) {
    if (attr.type === "SvelteDirective" && attr.kind === "Action" && attrKeyName(attr) === "help") {
      if (hasNonEmptyExpr(attr.expression)) return true;
    }
  }
  return false;
}

function isDirectChildOfHelpTip(node: AstNode): boolean {
  const parent = node.parent;
  if (!parent || parent.type !== "SvelteElement" || parent.kind !== "component") return false;
  if (elementName(parent) !== "HelpTip") return false;
  return hasNonEmptyAttr(parent.startTag?.attributes ?? [], "key");
}

function targetLabel(node: AstNode): string | null {
  const name = elementName(node);
  if (!name) return null;
  const attrs = node.startTag?.attributes ?? [];

  if (node.kind === "component") {
    return INTERACTIVE_COMPONENTS.has(name) ? `<${name}>` : null;
  }
  if (node.kind !== "html") return null;

  if (INTERACTIVE_HTML.has(name)) {
    if (name === "input") {
      const typeAttr = attrs.find((a) => a.type === "SvelteAttribute" && attrKeyName(a) === "type");
      if (typeAttr && staticAttrString(typeAttr)?.toLowerCase() === "hidden") return null;
    }
    return `<${name}>`;
  }

  const roleAttr = attrs.find((a) => a.type === "SvelteAttribute" && attrKeyName(a) === "role");
  const role = roleAttr ? staticAttrString(roleAttr) : null;
  if (role && INTERACTIVE_ROLES.has(role)) return `<${name} role="${role}">`;
  return null;
}

const rule: Rule.RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Require interactive UI controls to declare data-help-key, use:help, or be a direct child of <HelpTip key>.",
    },
    schema: [{ type: "object", properties: { emitHelpKeys: { type: "string" } }, additionalProperties: false }],
    messages: {
      missingHelpKey:
        "Interactive control {{control}} must declare data-help-key, use:help, or be a direct child of <HelpTip key>.",
    },
  },
  create(context) {
    if (IGNORED_FILE.test(context.filename)) return {};

    // ESLint has no end-of-run hook: append one key per line; tools/help-keys clears, dedupes and sorts.
    const emit = (context.options[0] as { emitHelpKeys?: string } | undefined)?.emitHelpKeys;

    const listeners: Record<string, (node: AstNode) => void> = {
      SvelteElement(node) {
        if (emit) {
          const keys = literalKeys(node);
          if (keys.length) appendFileSync(emit, keys.map((k) => `${k}\n`).join(""));
        }
        const control = targetLabel(node);
        if (!control) return;
        const attrs = node.startTag?.attributes ?? [];
        if (hasNonEmptyAttr(attrs, "data-help-key") || hasUseHelp(attrs) || isDirectChildOfHelpTip(node)) return;
        context.report({
          node: node as unknown as Rule.Node,
          messageId: "missingHelpKey",
          data: { control },
        });
      },
    };

    return listeners as unknown as Rule.RuleListener;
  },
};

export default rule;
