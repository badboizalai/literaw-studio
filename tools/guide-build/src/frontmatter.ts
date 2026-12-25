// Flat `key: value` front matter with one-line `[a, b]` arrays (guide-build.md §2): no YAML dependency.

export interface FrontMatter {
  title: string;
  order: number;
  keywords: string[];
  localeStatus: "done" | "draft";
}

export interface Parsed {
  meta: FrontMatter;
  body: string;
  /** Number of source lines before `body`. */
  bodyLine: number;
  errors: string[];
}

export function parseFrontMatter(source: string, fileName: string): Parsed {
  const text = source.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
  const match = /^---\n([\s\S]*?)\n---(?:\n|$)/.exec(text);
  const errors: string[] = [];
  const raw: Record<string, string> = {};
  if (!match) errors.push("thiếu front-matter");
  for (const line of match?.[1].split("\n") ?? []) {
    const kv = /^([a-z_]+):\s*(.*?)\s*$/.exec(line);
    if (kv) raw[kv[1]] = kv[2];
    else if (line.trim()) errors.push(`dòng không đọc được: ${line}`);
  }
  const list = /^\[(.*)\]$/.exec(raw.keywords ?? "")?.[1];
  const keywords = list?.split(",").map((k) => k.trim()).filter(Boolean) ?? [];
  const order = /^\d{1,2}$/.test(raw.order ?? "") ? Number(raw.order) : undefined;
  if (!raw.title) errors.push("thiếu title");
  if (order === undefined) errors.push("thiếu order (0–99)");
  if (!keywords.length) errors.push("thiếu keywords");
  if (raw.locale_status && raw.locale_status !== "done" && raw.locale_status !== "draft") errors.push("locale_status sai");
  return {
    meta: {
      title: raw.title || fileName,
      order: order ?? (Number.parseInt(fileName, 10) || 0),
      keywords,
      localeStatus: raw.locale_status === "draft" ? "draft" : "done",
    },
    body: match ? text.slice(match[0].length) : text,
    bodyLine: match ? match[0].split("\n").length - 1 : 0,
    errors,
  };
}
