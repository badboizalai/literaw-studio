// Post-render check (guide-build.md §3): anything outside this list fails the build.
// Relies on markdown-it escaping `<`, `>` and `"` in text and attribute values.

const any = /^[^<>]*$/;
const anchor = { id: /^[a-z0-9-]+$/ };
const ALLOWED: Record<string, Record<string, RegExp>> = {
  h1: anchor, h2: anchor, h3: anchor,
  p: {}, ul: {}, li: {}, strong: {}, em: {}, code: {}, pre: {}, blockquote: {},
  table: {}, thead: {}, tbody: {}, tr: {}, td: {}, mark: {}, br: {}, hr: {},
  ol: { start: /^\d+$/ },
  th: { scope: /^col$/ },
  a: { href: /^(#|guide:)/ },
  img: { src: /^\/guide\/media\/[a-z0-9_-]+\.webp$/, alt: any, width: /^\d+$/, height: /^\d+$/, loading: /^lazy$/ },
  button: { type: /^button$/, "data-guide-try": any },
  div: { "data-guide-shortcuts": any },
  section: { "data-guide-recipe": any },
};

export function checkAllowlist(html: string): string[] {
  const bad: string[] = [];
  for (const [tag] of html.matchAll(/<[^>]*>?/g)) {
    const m = /^<\/?([a-z][a-z0-9]*)((?: [a-z-]+="[^"<>]*")*)>$/.exec(tag);
    const rules = m && Object.hasOwn(ALLOWED, m[1]) ? ALLOWED[m[1]] : undefined;
    const ok =
      rules &&
      [...m![2].matchAll(/ ([a-z-]+)="([^"]*)"/g)].every(([, k, v]) => Object.hasOwn(rules, k) && rules[k].test(v));
    if (!ok) bad.push(tag);
  }
  return bad;
}
