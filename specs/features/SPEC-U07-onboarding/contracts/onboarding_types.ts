// SPEC-U07 — kiểu UI thuần cho onboarding. Kiểu IPC (onboarding_*, app_gpu_selftest, samples_*) sinh bởi tauri-specta.
// Đường dẫn tính từ ui/src/lib/onboarding/.
import type { MessageKey, ToolKey } from "../i18n/keys.gen";
import type { ModuleId, UiLevel } from "../shell/registry/panels";   // U01

export type Genre = "portrait" | "wedding" | "yearbook" | "studio" | "travel" | "street" | "social" | "product";
export type SkillLevel = "beginner" | "hobbyist" | "pro";
export const SKILL_TO_LEVEL: Record<SkillLevel, UiLevel> = { beginner: "oneclick", hobbyist: "basic", pro: "advanced" };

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
/** Quy tắc phân loại (thuần, test ở TC-UNIT-ONB-005):
 *  "unavailable" → cpu; "unknown" (quá hạn, lỗi khác, safe mode) → unknown;
 *  tier C, warp hoặc ms > 2000 → slow; còn lại → ready. */
export interface GpuSelftest { tier: "A" | "B" | "C"; warp: boolean; backend: "dx12" | "vulkan" | "warp"; adapterName: string; ms: number }
export type ClassifyGpu = (selftest: GpuSelftest | "unavailable" | "unknown",
                           ai: { initialized: boolean; provider: string | null } | null,   // provider: "cpu" hoặc GPU (AiRuntimeDto)
                           checkedAt: string) => GpuCheckResult;

/** tour.json */
export interface TourDef { version: 1; sampleId: string; steps: TourStep[] }
export interface TourStep {
  id: string;
  titleKey: MessageKey; bodyKey: MessageKey;
  /** helpKeys: phần tử `data-help-key` đầu tiên có trong DOM; không có sau 3 s → tự bỏ bước (REQ-U07-17) */
  target: { helpKeys: ToolKey[] } | { region: "canvas" };
  module: ModuleId;
  /** Tín hiệu hoàn tất bước (ipc-onboarding.md §3); `where` so khớp nông, `count` mặc định 1; chờ nhả chuột mới chuyển */
  completeOn: { event: string; where?: Record<string, unknown>; count?: number };
  requires?: { face?: boolean };       // `hasFace` của ảnh mẫu
}

export interface CoachMark {
  id: "cm01" | "cm02" | "cm03" | "cm04" | "cm05" | "cm06" | "cm07";
  textKey: MessageKey;                 // common.coach.cmNN
  trigger: { event: string; where?: Record<string, unknown>; count?: number } | { afterActiveMs: number };
  target?: { helpKey: ToolKey };
}
export interface CoachScheduler {
  /** Trả coach mark được phép hiện ngay hoặc null; tôn trọng ≤ 1 / 120 000 ms, hàng chờ 1 */
  offer(cm: CoachMark, now: number, ctx: { dragging: boolean; tourActive: boolean; dialogOpen: boolean }): CoachMark | null;
  dismiss(id: CoachMark["id"], disableAll: boolean): void;
}
