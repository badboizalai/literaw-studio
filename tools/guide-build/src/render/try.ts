import type MarkdownIt from "markdown-it";

export function renderTry(md: InstanceType<typeof MarkdownIt>): void {
  md.inline.ruler.before("link", "guide_try", (state, silent) => {
    const marker = /\[\[try:([^\r\n]*?)\]\]/y;
    marker.lastIndex = state.pos;
    const match = marker.exec(state.src);
    if (!match) return false;
    if (!silent) {
      const token = state.push("guide_try", "button", 0);
      token.content = match[1];
      token.meta = { lineOffset: state.src.slice(0, state.pos).split("\n").length - 1 };
    }
    state.pos = marker.lastIndex;
    return true;
  });
  md.renderer.rules.guide_try = (tokens, i) => {
    const key = tokens[i].content;
    return /^[a-zA-Z0-9_.]+$/.test(key)
      ? `<button type="button" data-guide-try="${key}"></button>`
      : md.utils.escapeHtml(`[[try:${key}]]`);
  };
}
