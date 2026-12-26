import defaults from "../../../../ui/src/lib/shell/registry/shortcuts.default.json" with { type: "json" };

const scopes = new Set<string>(defaults.actions.map((action) => action.scope));

export function lintShortcutScope(scope: string): string | undefined {
  if (!scopes.has(scope)) {
    return `phạm vi phím tắt không có trong shortcuts.default.json: ${scope} (hợp lệ: ${[...scopes].sort().join(", ")})`;
  }
}
