import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { GuideMetrics, LintResult } from "./lint/lint.ts";

export interface GuideCoverageReport {
  generatedAt: string;
  sprint: string;
  pass: boolean;
  summary: { errors: number; warnings: number };
  viArticles: number;
  tooltipDepth: GuideMetrics["tooltipDepth"];
  parity: GuideMetrics["parity"];
  sizes: GuideMetrics["sizes"];
}

export function buildReport(result: LintResult): GuideCoverageReport {
  const errors = result.diagnostics.filter((d) => d.level === "error").length;
  const warnings = result.diagnostics.length - errors;
  return {
    generatedAt: new Date().toISOString(),
    sprint: result.sprint,
    pass: !result.hasErrors,
    summary: { errors, warnings },
    viArticles: result.metrics.viArticles,
    tooltipDepth: result.metrics.tooltipDepth,
    parity: result.metrics.parity,
    sizes: result.metrics.sizes,
  };
}

export function toMarkdown(r: GuideCoverageReport): string {
  const pct = (v: number) => `${(v * 100).toFixed(1)} %`;
  const kb = (b: number) => `${(b / 1024).toFixed(1)} KB`;
  const parityFileRatio = r.parity.viFiles > 0 ? (r.parity.viFiles - r.parity.missingFiles.length) / r.parity.viFiles : 1;
  const parityAnchorRatio = r.parity.viAnchors > 0 ? r.parity.enMatchedAnchors / r.parity.viAnchors : 1;
  const lines = [
    `# Guide coverage — ${r.sprint}: ${r.pass ? "PASS" : "FAIL"}`,
    "",
    `Lỗi: ${r.summary.errors} · Cảnh báo: ${r.summary.warnings}`,
    "",
    "| Chỉ số | Giá trị | Ngưỡng (S8) |",
    "|---|---|---|",
    `| Số bài H2 vi có anchor | ${r.viArticles} | ≥ 40 |`,
    `| Độ sâu anchor tooltip (≥ 200 ký tự) | ${r.tooltipDepth.deep}/${r.tooltipDepth.total} (${pct(r.tooltipDepth.ratio)}) | ≥ 90 % |`,
    `| Parity tệp en/vi | ${r.parity.viFiles - r.parity.missingFiles.length}/${r.parity.viFiles} (${pct(parityFileRatio)}) | 100 % |`,
    `| Parity anchor en/vi | ${r.parity.enMatchedAnchors}/${r.parity.viAnchors} (${pct(parityAnchorRatio)}) | 100 % |`,
    `| Tổng dung lượng guide | ${kb(r.sizes.totalBytes)} | ≤ ${kb(r.sizes.maxTotalBytes)} |`,
    `| search-index.json (vi / en) | ${kb(r.sizes.searchIndexBytes.vi)} / ${kb(r.sizes.searchIndexBytes.en)} | ≤ ${kb(r.sizes.maxSearchIndexBytes)} |`,
    "",
  ];
  if (r.parity.missingFiles.length) {
    lines.push(`**Tệp en còn thiếu (${r.parity.missingFiles.length}):** ${r.parity.missingFiles.join(", ")}`, "");
  }
  if (r.parity.extraEnFiles.length) {
    lines.push(`**Tệp en không khớp tên vi (${r.parity.extraEnFiles.length}):** ${r.parity.extraEnFiles.join(", ")}`, "");
  }
  return lines.join("\n");
}

export function writeReport(result: LintResult, outDir: string): GuideCoverageReport {
  const report = buildReport(result);
  mkdirSync(outDir, { recursive: true });
  writeFileSync(join(outDir, "guide-coverage.json"), `${JSON.stringify(report, null, 2)}\n`);
  writeFileSync(join(outDir, "guide-coverage.md"), toMarkdown(report));
  return report;
}
