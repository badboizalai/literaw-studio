// Grid navigation and the rating/flag/label shortcuts (REQ-U02-12, -29).
import type { ColorLabel, Flag } from "../ipc/bindings";
import { DEFAULT_SHORTCUTS, type ShortcutAction } from "../shell/registry/shortcuts";

/** Cell the key moves to, or null when the key is not a navigation key. */
export function moveTarget(code: string, index: number, cols: number, pageRows: number, total: number): number | null {
  const step: Record<string, number> = {
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -cols,
    ArrowDown: cols,
    PageUp: -cols * pageRows,
    PageDown: cols * pageRows,
    Home: -total,
    End: total,
  };
  return code in step ? Math.max(0, Math.min(total - 1, index + step[code])) : null;
}

export type MetaEdit = { rating: number } | { flag: Flag | null } | { label: ColorLabel };

const EDITS: Record<string, MetaEdit> = {
  ...Object.fromEntries([0, 1, 2, 3, 4, 5].map((rating) => [`library.rate_${rating}`, { rating }])),
  "library.flag_pick": { flag: "pick" },
  "library.flag_reject": { flag: "reject" },
  "library.flag_clear": { flag: null },
  "library.label_red": { label: "red" },
  "library.label_yellow": { label: "yellow" },
  "library.label_green": { label: "green" },
  "library.label_blue": { label: "blue" },
};

export function metaActions(apply: (edit: MetaEdit) => unknown): ShortcutAction[] {
  return Object.entries(EDITS).map(([actionId, edit]) => ({
    ...DEFAULT_SHORTCUTS.find((a) => a.actionId === actionId)!,
    run: () => void apply(edit),
  }));
}
