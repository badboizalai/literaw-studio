// SPEC-U06 — kiểu dữ liệu tài sản guide (sinh lúc build) và API trình xem. Không phải kiểu IPC.
import type { ToolKey, MessageKey } from "../i18n/keys.gen";      // vị trí mã: ui/src/lib/guide/

export type GuideLocale = "vi" | "en";
export type GuideFile = string;                       // "03-chinh-sua-co-ban" (không đuôi)
export type GuideAnchorRef = `${GuideFile}#${string}`;

/** ui/public/guide/<locale>/toc.json (URL /guide/<locale>/toc.json) */
export interface GuideToc {
  locale: GuideLocale;
  buildHash: string;                                  // hash nội dung, dùng làm cache-buster
  pages: GuidePageMeta[];                             // sắp theo order
}
export interface GuidePageMeta {
  file: GuideFile;
  title: string;
  order: number;
  keywords: string[];
  localeStatus: "done" | "draft";
  /** Có mặt ở locale này hay là dự phòng vi (build chèn mục dự phòng) */
  fallbackFrom?: "vi";
  sections: { id: string; title: string; level: 2 | 3; chars: number }[];
  htmlBytes: number;
}

/** Một tài liệu trong chỉ mục: 1 mục H2/H3 */
export interface GuideSearchDoc {
  id: GuideAnchorRef;
  title: string;          // đã fold trong chỉ mục; bản gốc lưu ở storeFields
  keywords: string;
  body: string;           // văn bản thuần (bỏ markup), ≤ 4 000 ký tự/mục
}
export interface GuideSearchHit {
  ref: GuideAnchorRef;
  sectionTitle: string;
  pageTitle: string;
  snippet: string;        // ≤ 160 ký tự, bản gốc có dấu
  highlights: [start: number, end: number][];   // vị trí trong snippet gốc (ánh xạ từ vị trí fold)
  score: number;
}
/** API tìm kiếm tái sử dụng (Ctrl+K v1). Thuần trên chỉ mục đã nạp. */
export type SearchGuide = (query: string, opts?: { limit?: number; locale?: GuideLocale }) => GuideSearchHit[];

/** recipes/<id>.json — xem guide-recipe.schema.json */
export interface GuideRecipe {
  id: string;                                       // snake_case
  nameKey: MessageKey;                              // common.guide.recipe.<id>; cũng là `label` của dev_set_params
  sourceKinds: ("raw" | "rgb")[];
  patch: Record<string, unknown>;                   // JSON Merge Patch theo params.schema.json của P02
  note?: "starting_point";
}

/** Trạng thái điều hướng của trình xem */
export interface GuideNav {
  open(ref?: GuideAnchorRef, origin?: { sourceKey?: ToolKey | MessageKey; returnFocus?: HTMLElement }): Promise<void>;
  back(): void;
  forward(): void;
  close(): void;
  readonly current: { ref: GuideAnchorRef; locale: GuideLocale; shownLocale: GuideLocale; offsetRatio: number } | null;
  readonly history: readonly GuideAnchorRef[];      // ≤ 50
}

/** Kết quả phân giải nút "Dùng thử" */
export type TryResolution =
  | { ok: true; module: "edit"; panelId: string }
  /** common.guide.try_needs_image | common.shell.coming_soon | common.guide.try_needs_basic | common.guide.try_needs_advanced */
  | { ok: false; reasonKey: MessageKey };
