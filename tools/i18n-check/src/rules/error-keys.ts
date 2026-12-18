// IPC error-keys contract (SPEC-F04 REQ-F04-05, AC-F04-04): every ErrorCode in error-codes.json
// must have a corresponding non-empty key under common.error.* in every locale.
import { existsSync, readFileSync } from "node:fs";

export interface ErrorCodeEntry {
  code: string;
  messageKey: string;
  params?: string[];
}

interface ErrorCodesContract {
  codes?: ErrorCodeEntry[];
}

export interface ErrorKeyViolation {
  code: string;
  messageKey: string;
  locale: string;
  reason: "invalid_key" | "missing";
}

const ERROR_KEY_RE = /^common\.error\.[a-z0-9_]+$/;

/** Load ErrorCode entries from error-codes.json, or undefined when the file does not exist. */
export function loadErrorCodes(filePath: string): ErrorCodeEntry[] | undefined {
  if (!existsSync(filePath)) return undefined;
  const raw = JSON.parse(readFileSync(filePath, "utf8")) as ErrorCodesContract;
  return Array.isArray(raw.codes) ? raw.codes : [];
}

/** Check flattened key-value entries of a locale against the ErrorCode contract. */
export function checkErrorKeys(
  locale: string,
  entries: Map<string, string>,
  codes: ErrorCodeEntry[],
): ErrorKeyViolation[] {
  const out: ErrorKeyViolation[] = [];
  for (const entry of codes) {
    if (!ERROR_KEY_RE.test(entry.messageKey)) {
      out.push({ code: entry.code, messageKey: entry.messageKey, locale, reason: "invalid_key" });
      continue;
    }
    const value = entries.get(entry.messageKey);
    if (typeof value !== "string" || value.trim().length === 0) {
      out.push({ code: entry.code, messageKey: entry.messageKey, locale, reason: "missing" });
    }
  }
  return out;
}
