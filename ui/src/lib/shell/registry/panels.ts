// PanelRegistry thuần TS (không phụ thuộc Svelte): luật hiển thị theo chế độ và đếm control oneclick.
// Nguồn luật: specs/features/SPEC-U01-app-shell-modes/contracts/panel-registry.md §1, §3.
export type UiLevel = "oneclick" | "basic" | "advanced";
export type ModuleId = "library" | "edit" | "retouch" | "effects" | "export";
export type Region = "left" | "right";

const LEVEL_ORDER: Record<UiLevel, number> = { oneclick: 0, basic: 1, advanced: 2 };

export interface PanelDescriptor {
  id: string;
  module: ModuleId;
  region: Region;
  minLevel: UiLevel;
  maxLevel?: UiLevel;
  order: number;
  toolKey: string;
  /** Số control tương tác khi hiển thị ở oneclick; mặc định 1 (panel-registry.md §3). */
  oneclickControls?: number;
  paramPaths: string[];
  component: () => Promise<unknown>;
}

export interface PanelRegistry {
  register(d: PanelDescriptor): void;
  visible(module: ModuleId, level: UiLevel, region: Region): PanelDescriptor[];
  oneclickControlCount(module: ModuleId): number;
}

const shows = (d: PanelDescriptor, level: UiLevel) =>
  LEVEL_ORDER[d.minLevel] <= LEVEL_ORDER[level] &&
  (d.maxLevel === undefined || LEVEL_ORDER[level] <= LEVEL_ORDER[d.maxLevel]);

export function createPanelRegistry(): PanelRegistry {
  const panels: PanelDescriptor[] = [];
  return {
    register(d) {
      if (panels.some((p) => p.id === d.id)) throw new Error(`duplicate panel id: ${d.id}`);
      panels.push(d);
    },
    visible(module, level, region) {
      return panels
        .filter((d) => d.module === module && d.region === region && shows(d, level))
        .sort((a, b) => a.order - b.order);
    },
    oneclickControlCount(module) {
      return panels
        .filter((d) => d.module === module && shows(d, "oneclick"))
        .reduce((n, d) => n + (d.oneclickControls ?? 1), 0);
    },
  };
}
