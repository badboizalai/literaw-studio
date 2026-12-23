// Numeric entry and display (SPEC-U03 contracts/control-mapping.md §4, §7).
import type { ControlDescriptor } from "./ControlFactory";
import { decimals, snap } from "./scales";

export type NumericParse = { ok: true; value: number; clamped: boolean } | { ok: false; reason: "invalid" };

// No thousands separators: "1.234" would be ambiguous between vi and en.
const INPUT = /^\s*[+\-−]?\d+([.,]\d+)?\s*$/;

export function parseNumeric(input: string, d: ControlDescriptor): NumericParse {
  if (!INPUT.test(input)) return { ok: false, reason: "invalid" };
  const raw = Number(input.replace("−", "-").replace(",", "."));
  const clamped = raw < (d.min ?? -Infinity) || raw > (d.max ?? Infinity);
  return { ok: true, value: snap(raw, d), clamped };
}

export function formatNumeric(value: number, d: ControlDescriptor, locale: string): string {
  const digits = decimals(d.step ?? 1);
  const options: Intl.NumberFormatOptions = {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
    // Intl decides the spacing around "%".
    ...(d.unit === "%" && { style: "unit", unit: "percent" }),
  };
  // Round first, then + 0: never show "-0".
  const shown = Number(value.toFixed(digits)) + 0;
  const text = new Intl.NumberFormat(locale, options).format(shown).replace("-", "−");
  if (!d.unit || d.unit === "%") return text;
  return d.unit === "°" ? `${text}°` : `${text} ${d.unit}`;
}
