// Settings section registry. Contract: SPEC-U09 contracts/settings-sections.md.
import type { Component } from "svelte";
import type { MessageKey, ToolKey } from "../i18n/keys.gen";
import type { UiLevel } from "../shell/registry/panels";
import { searchSettings, toolKeys, type SearchHit } from "./search";

export interface SettingsSection {
  id: string;
  order: number;
  titleKey: MessageKey;
  /** Missing → the section is not shown (REQ-U09-07). */
  component?: () => Promise<{ default: Component }>;
  minLevel?: UiLevel;
  keywords: MessageKey[];
  controls: ToolKey[];
}
export interface SettingsRegistry {
  register(s: SettingsSection): void;
  list(level: UiLevel): SettingsSection[];
  search(q: string): SearchHit[];
}

const LEVELS: readonly UiLevel[] = ["oneclick", "basic", "advanced"];

export function createSettingsRegistry(): SettingsRegistry {
  const sections: SettingsSection[] = [];
  const shown = (level: UiLevel) =>
    sections
      .filter((s) => s.component && LEVELS.indexOf(s.minLevel ?? "oneclick") <= LEVELS.indexOf(level))
      .sort((a, b) => a.order - b.order);
  return {
    register(s) {
      if (sections.some((o) => o.id === s.id || o.order === s.order))
        throw new Error(`duplicate settings section: ${s.id} (${s.order})`);
      sections.push(s);
    },
    list: shown,
    search: (q) => searchSettings(shown("advanced"), q),
  };
}

// A section appears once its file exists: sections/<Id>.svelte (or .ts with a default export).
const files = import.meta.glob<{ default: Component }>("./sections/*.{svelte,ts}");
const builtin = (id: string, order: number, prefixes: string[], keywords: MessageKey[] = []): SettingsSection => {
  const name = `./sections/${id === "ai" ? "Ai" : id[0].toUpperCase() + id.slice(1)}`;
  return {
    id,
    order,
    titleKey: `common.settings.section.${id}` as MessageKey,
    component: files[`${name}.svelte`] ?? files[`${name}.ts`],
    keywords,
    controls: prefixes.flatMap((p) => toolKeys(`common.settings.${p}`)),
  };
};

export const builtinSections: SettingsSection[] = [
  builtin("general", 10, ["language_picker", "theme", "font_scale", "canvas_bg"], ["common.settings.language.title"]),
  builtin("hints", 20, ["tooltip_mode", "tooltip_delay"]),
  builtin("performance", 30, ["performance", "gpu"]),
  builtin("ai", 40, ["ai"]),
  builtin("storage", 50, ["cache", "paths", "sidecar", "history_persist"]),
  builtin("shortcuts", 60, ["shortcuts"]),
  builtin("about", 70, [], ["common.about.models.title"]),
  builtin("privacy", 80, ["privacy"]),
];

export const settingsRegistry = createSettingsRegistry();
builtinSections.forEach((s) => settingsRegistry.register(s));
