import type { ToolKey } from "../../i18n/keys.gen";
import type { ShortcutAction } from "../../shell/registry/shortcuts";

export function overlayShortcuts(
  toolKey: ToolKey,
  enabledWhen: () => boolean,
  toggle: () => void | Promise<void>,
): ShortcutAction[] {
  return (["edit", "retouch"] as const).map((scope) => ({
    actionId: `${scope}.mask_overlay`,
    keys: ["KeyO"],
    scope,
    toolKey,
    enabledWhen,
    run: toggle,
  }));
}
