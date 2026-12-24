// Trạng thái so sánh theo ảnh, chỉ trong phiên: không persist, không chạm tham số (REQ-U04-14).
export type CompareMode = "off" | "split" | "side_by_side";
export type CompareBase = "original" | "pre_retouch";

export interface CompareState {
  mode: CompareMode;
  peek: boolean; // đang giữ "\"
  orientation: "vertical" | "horizontal";
  divider: number; // 0..1
  base: CompareBase;
}

const DEFAULT: CompareState = { mode: "off", peek: false, orientation: "vertical", divider: 0.5, base: "original" };
// Map thường có chủ ý: `get` ghi vào đây từ trong `$derived`, SvelteMap sẽ báo state_unsafe_mutation.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const states = new Map<string, CompareState>();

export const compareStore = {
  get(imageId: string): CompareState {
    let found = states.get(imageId);
    if (!found) {
      const state = $state({ ...DEFAULT });
      states.set(imageId, (found = state));
    }
    return found;
  },
  set(imageId: string, patch: Partial<CompareState>): void {
    Object.assign(compareStore.get(imageId), patch);
  },
};
