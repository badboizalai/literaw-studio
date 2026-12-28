// Grid multi-selection (REQ-U02-29). Indices are positions in the listed folder.
export interface Selection {
  ids: ReadonlySet<string>;
  primary?: string;
  /** Start of a Shift range. */
  anchor: number;
  /** Keyboard cursor. */
  focus: number;
}

export interface Mods {
  shift?: boolean;
  ctrl?: boolean;
}

export const emptySelection: Selection = { ids: new Set(), anchor: 0, focus: 0 };

export function select(s: Selection, index: number, mods: Mods, idAt: (i: number) => string | undefined): Selection {
  const ids = new Set(mods.ctrl ? s.ids : []);
  if (mods.shift) {
    for (let i = Math.min(s.anchor, index); i <= Math.max(s.anchor, index); i++) {
      const id = idAt(i);
      if (id) ids.add(id);
    }
    return { ids, anchor: s.anchor, focus: index, primary: idAt(index) ?? ids.values().next().value };
  }
  const id = idAt(index);
  if (id && !ids.delete(id)) ids.add(id);
  return { ids, anchor: index, focus: index, primary: id && ids.has(id) ? id : ids.values().next().value };
}
