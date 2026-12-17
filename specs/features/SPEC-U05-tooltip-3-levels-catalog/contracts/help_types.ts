// SPEC-U05 — kiểu UI thuần cho tầng nội dung tooltip. Không phải kiểu IPC (không có command mới).
// Dựa trên `ToolKey`, `HelpTarget`, `tTool()` của SPEC-F05 (contracts/i18n_api.ts).
import type { ToolKey, MessageKey } from "$lib/i18n"; // sinh bởi T-F05-07

/** Nội dung một tool-leaf đã được tách cho hiển thị (locale hiện tại). */
export interface HelpEntry {
  key: ToolKey;
  label: string;
  short: string;                    // ≤ 80 grapheme (DEC-010)
  long: LongSections;               // REQ-U05-04
  guideAnchor: GuideAnchor;         // "<file>#<anchor>"
  media?: HelpMedia;                // có khi help-media.json có mục
}

export interface LongSections {
  what: string;                     // phần trước nhãn "Khi nào dùng:"
  when?: string;
  typical?: string;
  pitfall?: string;
  /** true khi không tách được → hiển thị `raw` nguyên khối */
  unstructured: boolean;
  raw: string;
}

/** Tách `tooltip_long` theo nhãn phần của locale (common.tooltip.when/typical/pitfall + ':'). Thuần, không ném lỗi. */
export type ParseLong = (raw: string, sectionLabels: { when: string; typical: string; pitfall: string }) => LongSections;

export type GuideAnchor = `${string}#${string}`;

/** help-media.json — sinh lúc build bởi tools/help-media (schema: help-media.schema.json) */
export interface HelpMediaManifest {
  version: 1;
  entries: Record<string /* ToolKey */, HelpMedia>;
  totalBytes: number;
}
export interface HelpMedia {
  file: string;                     // "assets/help/edit.basic.highlights.webp"
  hiDpiFile?: string;               // 480×300
  width: 240; height: 150;
  bytes: number;                    // ≤ 81920
  animated: boolean;
  frames: number;
  durationMs: number;               // ≤ 3000
  loopCount: 2 | 1;                 // ảnh tĩnh = 1
  posterFile?: string;              // khung đầu PNG/WebP tĩnh cho reduced-motion
}

/** Registry runtime (REQ-U05-12). Một instance/ứng dụng; dùng bởi use:help & HelpTip. */
export interface HelpRegistry {
  register(el: Element, key: ToolKey): () => void;    // trả hàm hủy (gọi khi unmount)
  mounted(): ReadonlyMap<ToolKey, number>;            // key → số phần tử đang mount
  missing(locale: string): ToolKey[];                 // key mount nhưng thiếu trường ở locale
  snapshot(): HelpCoverageSnapshot;                   // E2E đọc qua window.__literawHelp (chỉ bản test/dev)
}
export interface HelpCoverageSnapshot {
  route: string; uiLevel: "oneclick" | "basic" | "advanced";
  interactiveWithoutKey: string[];                    // selector CSS ngắn của phần tử thiếu data-help-key
  keys: ToolKey[];
}

/** Báo cáo phủ CI (REQ-U05-22) — help-coverage.json */
export interface HelpCoverageReport {
  generatedAt: string; commit: string; sprint: string;
  totals: { toolLeaves: number; uiKeys: number };
  byLocale: Record<string, { complete4: number; longStructured: number; anchorValid: number }>; // tỉ lệ 0..1
  media: { withMedia: number; bytes: number };
  byModule: Record<string, { missing: ToolKey[]; anchorSemanticWarn: ToolKey[] }>;
  thresholds: { complete4: number; anchorValidEn: number; media: number };
  pass: boolean;
}

/** Sự kiện tầng 3 — định nghĩa bởi F05 (REQ-F05-14), nhắc lại để tham chiếu. */
export interface OpenGuideEvent { anchor: GuideAnchor; sourceKey: ToolKey | MessageKey }
