// ShortcutRegistry + dispatcher an toàn với IME, thuần TS. Hợp đồng: SPEC-U01 contracts/shell_types.ts.
import defaults from "./shortcuts.default.json";
import type { ModuleId } from "./panels";
import { isModifierOnly, isReserved } from "./reserved";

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
export interface ApplyReport {
  conflicts: Conflict[];
  reserved: { actionId: string; combo: KeyCombo }[];
  unknownActions: string[];
}
export interface DispatchContext {
  module: ModuleId;
  inTextInput: boolean;
  composing: boolean;
}

export const DEFAULT_SHORTCUTS = defaults.actions as ShortcutSpec[];

/** Bản sao SPEC-U09 contracts/shortcuts.lightroom.json (test so khớp). */
export const LIGHTROOM_PRESET: Record<string, KeyCombo[]> = {
  "shell.module_library": ["KeyG"],
  "shell.module_edit": ["KeyD"],
  "batch.copy": ["Ctrl+Shift+KeyC"],
  "batch.paste": ["Ctrl+Shift+KeyV"],
  "batch.sync": ["Ctrl+Shift+KeyS"],
  "batch.auto_sync_toggle": ["Ctrl+Alt+Shift+KeyA"],
  "edit.auto_tone": ["Ctrl+KeyU"],
  "view.zoom_toggle": ["KeyZ", "Space"],
  "view.compare_split": ["KeyY"],
  "view.peek_original": ["Backslash"],
  "view.clipping_toggle": ["KeyJ"],
  "export.open_dialog": ["Ctrl+Shift+KeyE"],
  "export.with_previous": ["Ctrl+Alt+Shift+KeyE"],
  "library.flag_pick": ["KeyP"],
  "library.flag_reject": ["KeyX"],
  "library.flag_none": ["KeyU"],
  "settings.open": ["Ctrl+Comma"],
};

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

/** Tổ hợp cho bộ ghi phím (U09); null khi IME đang soạn hoặc mới có phím bổ trợ (REQ-U01-29). */
export function recordCombo(e: KeyboardEvent, composing: boolean): KeyCombo | null {
  if (composing || e.isComposing || e.keyCode === 229) return null;
  const combo = comboOf(e);
  return isModifierOnly(combo) ? null : combo;
}

export function createShortcutRegistry(label: (toolKey: string, locale: string) => string) {
  const actions: ShortcutAction[] = [];
  let preset: Record<string, KeyCombo[]> = {};
  let overrides = new Map<string, KeyCombo[]>();
  const listeners = new Set<() => void>();
  const changed = () => listeners.forEach((cb) => cb());

  /** `keys` của `a` trừ tổ hợp mà hành động khác (cùng phạm vi/global) đang giữ theo `held`. */
  const without = (a: ShortcutAction, keys: KeyCombo[], held: (id: string) => KeyCombo[] | undefined) =>
    keys.filter((k) => !actions.some((b) => b !== a && overlaps(a.scope, b.scope) && held(b.actionId)?.includes(k)));
  /** Nền ⊕ preset; preset lấy mất phím nền trùng với nó (trừ khi hành động của preset đã bị ghi đè). */
  const layered = (a: ShortcutAction, ov: Map<string, KeyCombo[]>) =>
    preset[a.actionId] ?? without(a, a.keys, (id) => (ov.has(id) ? undefined : preset[id]));
  /** Bảng hiệu lực; ghi đè thắng phím lớp dưới, kể cả của hành động đăng ký sau (REQ-U01-28). */
  const effective = (): ShortcutAction[] =>
    actions.map((a) => ({
      ...a,
      keys: [...(overrides.get(a.actionId) ?? without(a, layered(a, overrides), (id) => overrides.get(id)))],
    }));

  return {
    register(action: ShortcutAction): void {
      if (actions.some((a) => a.actionId === action.actionId))
        throw new Error(`duplicate shortcut action: ${action.actionId}`);
      const clash = findConflicts([...actions, action])[0];
      if (clash) throw new Error(`shortcut conflict on ${clash.combo}: ${clash.a} / ${clash.b}`);
      actions.push(action);
    },
    applyOverrides(name: "literaw" | "lightroom", next: Record<string, KeyCombo[]>): ApplyReport {
      preset = name === "lightroom" ? LIGHTROOM_PRESET : {};
      const report: ApplyReport = { conflicts: [], reserved: [], unknownActions: [] };
      const accepted = new Map<string, KeyCombo[]>();
      for (const [actionId, keys] of Object.entries(next)) {
        const action = actions.find((a) => a.actionId === actionId);
        if (!action) {
          report.unknownActions.push(actionId);
          continue;
        }
        // Chủ sở hữu được giữ phím dành riêng của chính nó (Ctrl+Comma, F6…).
        const own = [...action.keys, ...(preset[actionId] ?? [])];
        const bad = keys.filter((k) => isReserved(k) && !own.includes(k));
        report.reserved.push(...bad.map((combo) => ({ actionId, combo })));
        if (!bad.length) accepted.set(actionId, [...keys]);
      }
      // Gỡ một ghi đè trả phím cũ về, có thể đụng ghi đè khác → lặp đến khi hết.
      for (;;) {
        const table = actions.map((a) => ({ ...a, keys: accepted.get(a.actionId) ?? layered(a, accepted) }));
        const clashes = findConflicts(table).filter((c) => accepted.has(c.a) || accepted.has(c.b));
        if (!clashes.length) break;
        report.conflicts.push(...clashes);
        for (const c of clashes) {
          accepted.delete(c.a);
          accepted.delete(c.b);
        }
      }
      overrides = accepted;
      changed();
      return report;
    },
    resetAction(actionId: string): void {
      if (overrides.delete(actionId)) changed();
    },
    listActions: effective,
    onChange(cb: () => void): () => void {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
    conflicts: () => findConflicts(effective()),
    /** true = đã xử lý (đã preventDefault). */
    dispatch(e: KeyboardEvent, ctx: DispatchContext): boolean {
      const combo = comboOf(e);
      const action = effective().find(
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
      effective().map((a) => ({
        scope: a.scope,
        actionId: a.actionId,
        label: label(a.toolKey, locale),
        keys: a.keys,
      })),
  };
}
