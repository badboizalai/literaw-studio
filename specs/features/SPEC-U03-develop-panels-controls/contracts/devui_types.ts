// Hợp đồng TS — SPEC-U03 (Approved, CHG-0022). Vị trí: ui/src/lib/develop/**.
// Kiểu IPC (ParamMeta, DevelopParams, CurveSamples, ColorSample …) sinh bởi tauri-specta (F04) — KHÔNG viết tay.
import type { ToolKey, MessageKey } from "../../SPEC-F05-i18n-tooltip-foundation/contracts/i18n_api";
import type { UiLevel } from "../../SPEC-U01-app-shell-modes/contracts/shell_types";
import type { ParamMeta, SourceKind } from "../../SPEC-P02-processing-graph-params/contracts/params.d";

// ───────── Control ─────────
export type ControlKind = "slider" | "toggle" | "segmented" | "select" | "curve" | "wheel" | "resource";
export type ScaleKind = "linear" | "mired" | "percent" | "angle";

export interface ControlDescriptor {
  kind: ControlKind;
  path: string;                 // JSON Pointer, vd "/tone/shadows"; wheel: path nhóm "/grading/shadows"
  toolKey: ToolKey;             // = ParamMeta.i18n (DEC-007)
  minLevel: UiLevel;            // = ParamMeta.tier (REQ-U03-03)
  scale: ScaleKind;
  min?: number; max?: number; step?: number;
  default: unknown; defaultRgb?: unknown; neutral: unknown;
  unit?: string;                // không dịch
  options?: unknown[];
  bipolar: boolean;             // min < neutral < max
  disabledReasonKey?: MessageKey;
}
export interface ControlFactory {
  describe(meta: ParamMeta, override?: Partial<Pick<ControlDescriptor, "kind" | "scale">>): ControlDescriptor;
  /** Nhóm {h,s,l} → 1 wheel. */
  describeWheel(groupPath: string, metas: ParamMeta[], toolKey: ToolKey): ControlDescriptor;
}

// ───────── Thang slider ─────────
export interface SliderScale {
  toPos(value: number): number;   // [0,1]
  fromPos(pos: number): number;   // đã làm tròn theo step + kẹp
}
export declare function makeScale(d: ControlDescriptor): SliderScale;

// ───────── Nhập số (CMP-02) ─────────
export type NumericParse =
  | { ok: true; value: number; clamped: boolean }
  | { ok: false; reason: "invalid" };
export declare function parseNumeric(input: string, d: ControlDescriptor): NumericParse;
export declare function formatNumeric(value: number, d: ControlDescriptor, locale: string): string;

// ───────── Commit (REQ-U03-04, -34) ─────────
export interface ParamCommitter {
  begin(path: string): string;                       // trả dragId
  push(path: string, value: unknown, dragId?: string): void; // ≤ 1 dev_set_params/khung (throttleLatest)
  end(dragId: string): Promise<void>;                // flush ngay
  /** "section": 1 dev_set_params{patch:{<s>:null…}, label:"reset"}; "all": dev_reset_params{scope:"all"} (REQ-U03-13). */
  reset(scope: "section" | "all", sections?: string[]): Promise<void>;
}

// ───────── Manifest panel ─────────
export interface PanelManifest {
  version: 1;
  module: "edit";
  panels: Array<{
    id: string;                 // khớp U01 panel-registry.md (edit.basic, edit.color, edit.curve …)
    toolKey: ToolKey;           // tiêu đề panel
    resetSections: string[];    // section reset bởi "Đặt lại" (REQ-U03-13)
    groups: Array<{
      id: string;
      titleKey?: ToolKey;
      items: Array<
        | { path: string; widget?: "curve" | "wb_temp" | "resource" | "toggle"; scale?: ScaleKind } // "toggle" cho enum 2 giá trị (vd. /denoise/mode: classic↔ai, Q-P09-07)
        | { wheel: string; paths: string[]; toolKey: ToolKey }
        | { action: "auto" | "wb_picker" | "hsl_tat" | "crop_tool" | "lut_import" | "view_100" | "rotate_flip"; toolKey: ToolKey; paths?: string[] } // paths: lá do action ghi (rotate_flip → geom_rotate P10), tính vào test phủ
      >;
    }>;
  }>;
  /** Path thuộc spec khác (mask, retouch, heal, effects, ai, look/preset…). */
  ownedElsewhere: Array<{ prefix: string; owner: string }>;
}
export interface CoverageReport { missing: string[]; extra: string[]; duplicate: string[] }
export declare function checkCoverage(m: PanelManifest, catalog: ParamMeta[], source: SourceKind): CoverageReport;

// ───────── Histogram (REQ-U03-14..17) ─────────
export interface HistogramData { version: number; bins: 256; r: Uint32Array; g: Uint32Array; b: Uint32Array; l: Uint32Array }
export type HistRegion = "blacks" | "shadows" | "exposure" | "highlights" | "whites";
export const HIST_REGION_PATH: Record<HistRegion, string> = {
  blacks: "/tone/blacks", shadows: "/tone/shadows", exposure: "/exposure/ev",
  highlights: "/tone/highlights", whites: "/tone/whites",
};
export declare function decodeHistogram(frameBody: DataView): HistogramData | null; // F04 binary-frames kind=1
export declare function clipState(h: HistogramData): { highlights: boolean; shadows: boolean };

// ───────── Công cụ trên ảnh (tiêu thụ CanvasToolHost của SPEC-U04) ─────────
export interface CanvasPointer { u: number; v: number; /* tọa độ chuẩn hóa khung hiển thị V ∈ [0,1]² */ buttons: number; shift: boolean; alt: boolean; pressure?: number }
export interface CanvasTool {
  id: "wb_picker" | "hsl_tat" | "crop" | "straighten";
  toolKey: ToolKey;
  cursor: "crosshair" | "ns-resize" | "move" | "default";
  /** true = công cụ cần thấy toàn khung chưa crop (crop tool). */
  wantsUncropped?: boolean;
  onPointerDown(p: CanvasPointer): void;
  onPointerMove(p: CanvasPointer): void;
  onPointerUp(p: CanvasPointer): void;
  onKey(e: KeyboardEvent): boolean;   // Esc thoát
  /** Vẽ handle lên lớp overlay công cụ (U04), tọa độ CSS px. */
  draw(ctx: CanvasRenderingContext2D, toCss: (u: number, v: number) => [number, number]): void;
}
