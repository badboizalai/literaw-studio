// Phím dành riêng (REQ-U01-28): U01 sở hữu danh sách, U09 dùng để từ chối.
export const RESERVED_COMBOS: readonly string[] = [
  "Escape",
  "F1",
  "F6",
  "Shift+F6",
  "Alt+F4",
  "Ctrl+Alt+Delete",
  "Ctrl+Comma",
];

/** Tổ hợp kết thúc bằng phím bổ trợ, tức là chưa có phím chính. */
export const isModifierOnly = (combo: string): boolean =>
  /(^|\+)(Ctrl|Alt|Shift|Meta|(Control|Alt|Shift|Meta|OS)(Left|Right))$/.test(combo);

export const isReserved = (combo: string): boolean =>
  RESERVED_COMBOS.includes(combo) || combo.split("+").includes("Meta") || isModifierOnly(combo);
