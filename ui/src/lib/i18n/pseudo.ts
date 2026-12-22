// vi-XA (SPEC-F05 REQ-F05-23): dev/test only. Pads each message by 40% and keeps the text and diacritics,
// so layouts that clip or overflow show up in screenshots. Not listed in _meta.json (no locales/vi-XA.json).
export function pseudo(message: string): string {
  const pad = "~".repeat(Math.ceil(message.length * 0.4));
  return `[${message}${pad}]`;
}
