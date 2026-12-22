// Locale-aware number, date and byte-size formatting (SPEC-F05, REQ-F05-19).
// Takes the Intl tag from locales/_meta.json (`intl`), e.g. "vi-VN". Unit labels are not translated.

const numberFormats = new Map<string, Intl.NumberFormat>();
const dateFormats = new Map<string, Intl.DateTimeFormat>();
const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function formatNumber(value: number, intl: string): string {
  let f = numberFormats.get(intl);
  if (!f)
    numberFormats.set(
      intl,
      (f = new Intl.NumberFormat(intl, { maximumFractionDigits: 1 })),
    );
  return f.format(value);
}

export function formatDate(date: Date, intl: string): string {
  let f = dateFormats.get(intl);
  if (!f)
    dateFormats.set(
      intl,
      (f = new Intl.DateTimeFormat(intl, {
        day: "2-digit",
        month: "2-digit",
        year: "numeric",
      })),
    );
  return f.format(date);
}

/** Base 1024, as in the plan; the unit suffix stays as-is for every locale. */
export function formatBytes(bytes: number, intl: string): string {
  let value = bytes;
  let i = 0;
  while (value >= 1024 && i < UNITS.length - 1) {
    value /= 1024;
    i++;
  }
  return `${formatNumber(value, intl)} ${UNITS[i]}`;
}
