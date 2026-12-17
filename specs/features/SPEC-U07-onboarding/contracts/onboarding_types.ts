// SPEC-U07 — kiểu UI thuần cho onboarding. Kiểu IPC (onboarding_*, app_gpu_selftest, samples_*) sinh bởi tauri-specta.
import type { MessageKey, ToolKey } from "$lib/i18n";
import type { UiLevel } from "$lib/shell/types";      // U01

export type Genre = "portrait" | "wedding" | "yearbook" | "studio" | "travel" | "street" | "social" | "product";
export type SkillLevel = "beginner" | "hobbyist" | "pro";
export const SKILL_TO_LEVEL: Record<SkillLevel, UiLevel> = { beginner: "oneclick", hobbyist: "basic", pro: "advanced" };

/** Registry bước wizard — spec khác có thể chèn bước (REQ: điểm mở rộng §2). */
export interface WizardStep {
  id: "language" | "genre" | "gpu" | "level" | (string & {});
  order: number;                       // 10, 20, 30, 40; bước chèn dùng số xen giữa
  titleKey: MessageKey;
  component: unknown;                  // Svelte component (props: { state, onNext })
  defaultApply(state: OnboardingDraft): void;   // dùng khi Bỏ qua
  required?: false;                    // mọi bước đều bỏ qua được (yêu cầu skippable)
}
export interface OnboardingDraft {
  locale: "vi" | "en";
  genres: Genre[];                     // 0..3
  gpu?: GpuCheckResult;
  skill: SkillLevel;
}

export type GpuVerdict = "ready" | "slow" | "cpu" | "unknown";
export interface GpuCheckResult {
  verdict: GpuVerdict;
  tier?: "A" | "B" | "C";
  adapterName?: string;                // không chứa thông tin định danh người dùng
  backend?: "dx12" | "vulkan" | "warp" | "cpu";
  warp: boolean;
  selftestMs?: number;
  ai: "directml" | "cpu" | "unknown";
  checkedAt: string;                   // ISO
}
/** Quy tắc phân loại (thuần, test ở TC-UNIT-ONB-005) */
export type ClassifyGpu = (info: { gpu?: { name: string; backend: string; vramMb: number } | null },
                           selftest: { ok: boolean; tier?: "A" | "B" | "C"; warp: boolean; ms: number } | "timeout" | "error",
                           ai: { provider: "directml" | "cpu" } | null) => GpuCheckResult;

/** tour.json */
export interface TourDef { version: 1; sampleId: string; steps: TourStep[] }
export interface TourStep {
  id: string;
  titleKey: MessageKey; bodyKey: MessageKey;
  target: { helpKey: ToolKey } | { region: "canvas" | "panel-right" | "topbar" };
  module: "library" | "edit" | "retouch" | "effects" | "export";
  /** Sự kiện ứng dụng hoàn tất bước; `where` so khớp nông trên payload */
  completeOn: { event: string; where?: Record<string, unknown> };
  requires?: { feature?: string; face?: boolean; model?: string };   // thiếu → tự bỏ qua (REQ-U07-17)
  placement?: "auto" | "top" | "bottom" | "left" | "right";
}

export interface CoachMark {
  id: "cm01" | "cm02" | "cm03" | "cm04" | "cm05" | "cm06" | "cm07";
  textKey: MessageKey;                 // common.coach.cmNN
  trigger: { event: string; where?: Record<string, unknown>; count?: number } | { afterActiveMs: number };
  target?: { helpKey: ToolKey };
  repeat: "once" | "per_install";
}
export interface CoachScheduler {
  /** Trả coach mark được phép hiện ngay hoặc null; tôn trọng ≤ 1 / 120 000 ms, hàng chờ 1 */
  offer(cm: CoachMark, now: number, ctx: { dragging: boolean; tourActive: boolean; dialogOpen: boolean }): CoachMark | null;
  dismiss(id: CoachMark["id"], disableAll: boolean): void;
}
