import type { PresetGroup } from "../ipc/bindings";

export const PRESET_GROUPS: readonly PresetGroup[] = [
  "tone", "color", "look", "detail", "effects", "wb", "retouch", "optics", "crop_aspect",
];
const OPT_IN: readonly PresetGroup[] = ["wb", "retouch", "optics", "crop_aspect"];

/** Everything but the opt-in groups (REQ-L01-09). */
export const defaultGroups = (groups: readonly PresetGroup[]) => groups.filter((g) => !OPT_IN.includes(g));
