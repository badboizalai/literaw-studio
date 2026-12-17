// I18N-LEN (SPEC-F05 REQ-F05-05): lengths are grapheme clusters (Intl.Segmenter), not UTF-16 units.
const seg = new Intl.Segmenter(undefined, { granularity: "grapheme" });

export function graphemeLength(s: string): number {
  let n = 0;
  for (const _ of seg.segment(s)) n++;
  return n;
}
