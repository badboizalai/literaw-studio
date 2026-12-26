import type MarkdownIt from "markdown-it";

export function renderShortcuts(md: InstanceType<typeof MarkdownIt>): void {
  md.block.ruler.before(
    "paragraph",
    "guide_shortcuts",
    (state, startLine, _endLine, silent) => {
      if (state.sCount[startLine] - state.blkIndent >= 4) return false;
      const line = state.src.slice(state.bMarks[startLine] + state.tShift[startLine], state.eMarks[startLine]);
      const match = /^\[\[shortcuts:([^\r\n]*?)\]\]\s*$/.exec(line);
      if (!match) return false;
      if (!silent) {
        const token = state.push("guide_shortcuts", "div", 0);
        token.content = match[1];
        token.map = [startLine, startLine + 1];
        state.line = startLine + 1;
      }
      return true;
    },
    { alt: ["paragraph"] },
  );

  md.renderer.rules.guide_shortcuts = (tokens, i) => {
    const scope = tokens[i].content;
    return /^[a-z]+$/.test(scope)
      ? `<div data-guide-shortcuts="${scope}"></div>\n`
      : `<p>${md.utils.escapeHtml(`[[shortcuts:${scope}]]`)}</p>\n`;
  };
}
