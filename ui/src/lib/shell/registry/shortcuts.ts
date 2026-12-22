// ShortcutRegistry + dispatcher an toàn với IME, thuần TS. Hợp đồng: SPEC-U01 contracts/shell_types.ts.
// applyOverrides/listActions/resetAction/onChange thuộc T-U01-CHG9-01.
import defaults from "./shortcuts.default.json";
import type { ModuleId } from "./panels";

export type ShortcutScope = "global" | ModuleId;
/** "Ctrl+Alt+Shift+<KeyboardEvent.code>", đúng thứ tự đó. */
export type KeyCombo = string;

export interface ShortcutSpec {
  actionId: string;
  keys: KeyCombo[];
  scope: ShortcutScope;
  toolKey: string;
  allowInTextInput?: boolean;
  note?: string;
}
export interface ShortcutAction extends ShortcutSpec {
  enabledWhen?: () => boolean;
  run: () => void | Promise<void>;
}
export interface Conflict {
  combo: KeyCombo;
  a: string;
  b: string;
}
export interface DispatchContext {
  module: ModuleId;
  inTextInput: boolean;
  composing: boolean;
}

export const DEFAULT_SHORTCUTS = defaults.actions as ShortcutSpec[];

const overlaps = (a: ShortcutScope, b: ShortcutScope) => a === b || a === "global" || b === "global";

export function findConflicts(actions: readonly ShortcutSpec[]): Conflict[] {
  return actions.flatMap((b, i) =>
    actions
      .slice(0, i)
      .filter((a) => overlaps(a.scope, b.scope))
      .flatMap((a) => b.keys.filter((k) => a.keys.includes(k)).map((combo) => ({ combo, a: a.actionId, b: b.actionId }))),
  );
}

const NON_TEXT_INPUTS = ["button", "checkbox", "color", "file", "radio", "range", "reset", "submit"];

export function isTextInput(el: Element | null): boolean {
  if (el instanceof HTMLInputElement) return !NON_TEXT_INPUTS.includes(el.type);
  // closest() thay cho isContentEditable: jsdom không hiện thực thuộc tính đó.
  return el instanceof HTMLTextAreaElement || !!el?.closest('[contenteditable]:not([contenteditable="false"])');
}

const comboOf = (e: KeyboardEvent): KeyCombo =>
  [e.metaKey && "Meta", e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.code]
    .filter(Boolean)
    .join("+");

export function createShortcutRegistry(label: (toolKey: string, locale: string) => string) {
  const actions: ShortcutAction[] = [];
  return {
    register(action: ShortcutAction): void {
      if (actions.some((a) => a.actionId === action.actionId))
        throw new Error(`duplicate shortcut action: ${action.actionId}`);
      const clash = findConflicts([...actions, action])[0];
      if (clash) throw new Error(`shortcut conflict on ${clash.combo}: ${clash.a} / ${clash.b}`);
      actions.push(action);
    },
    conflicts: () => findConflicts(actions),
    /** true = đã xử lý (đã preventDefault). */
    dispatch(e: KeyboardEvent, ctx: DispatchContext): boolean {
      const combo = comboOf(e);
      const action = actions.find(
        (a) => (a.scope === "global" || a.scope === ctx.module) && a.keys.includes(combo),
      );
      if (!action) return false;
      // keyCode 229: một số IME không đặt isComposing ở keydown đầu tiên.
      if (ctx.composing || e.isComposing || e.keyCode === 229 || ctx.inTextInput) {
        const survives = e.ctrlKey || e.altKey || /^(Escape|F\d+)$/.test(e.code);
        // AltGr = Ctrl+Alt trên Windows: đang gõ ký tự, không phải phím tắt.
        if (!action.allowInTextInput || !survives || e.getModifierState("AltGraph")) return false;
      }
      if (action.enabledWhen && !action.enabledWhen()) return false;
      e.preventDefault();
      void action.run();
      return true;
    },
    list: (locale: string) =>
      actions.map((a) => ({
        scope: a.scope,
        actionId: a.actionId,
        label: label(a.toolKey, locale),
        keys: [...a.keys],
      })),
  };
}
