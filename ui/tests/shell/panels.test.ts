// TC-UNIT-UI-003, TC-UNIT-SHELL-002: panel hiển thị đúng bảng theo 3 chế độ (REQ-U01-04, -05).
// TC-UNIT-SHELL-003: đếm control oneclick của module Chỉnh sửa ≤ 8 (REQ-U01-06).
import { describe, expect, it } from "vitest";
import {
  createPanelRegistry,
  type PanelDescriptor,
  type UiLevel,
} from "../../src/lib/shell/registry/panels";

const panel = (
  p: Pick<PanelDescriptor, "id" | "region" | "minLevel" | "order"> & Partial<PanelDescriptor>,
): PanelDescriptor => ({
  module: "edit",
  toolKey: `tool.${p.id}`,
  paramPaths: [],
  component: async () => ({}),
  ...p,
});

// Registry mẫu 12 panel theo panel-registry.md §2 (module edit).
const sample = () => {
  const reg = createPanelRegistry();
  [
    panel({ id: "preset.browser", region: "left", minLevel: "oneclick", order: 0, oneclickControls: 2 }),
    panel({ id: "edit.oneclick", region: "right", minLevel: "oneclick", maxLevel: "oneclick", order: 0, oneclickControls: 4 }),
    panel({ id: "edit.basic", region: "right", minLevel: "basic", order: 1 }),
    panel({ id: "edit.color", region: "right", minLevel: "basic", order: 2 }),
    panel({ id: "edit.crop", region: "right", minLevel: "basic", order: 3 }),
    panel({ id: "edit.profile", region: "right", minLevel: "basic", order: 4 }),
    panel({ id: "edit.curve", region: "right", minLevel: "advanced", order: 5 }),
    panel({ id: "edit.hsl", region: "right", minLevel: "advanced", order: 6 }),
    panel({ id: "edit.grading", region: "right", minLevel: "advanced", order: 7 }),
    panel({ id: "edit.detail", region: "right", minLevel: "advanced", order: 8 }),
    panel({ id: "edit.optics", region: "right", minLevel: "advanced", order: 9 }),
    panel({ id: "edit.mask", region: "right", minLevel: "advanced", order: 10 }),
  ].forEach((d) => reg.register(d));
  return reg;
};

const expected: Record<UiLevel, { left: string[]; right: string[] }> = {
  oneclick: { left: ["preset.browser"], right: ["edit.oneclick"] },
  basic: {
    left: ["preset.browser"],
    right: ["edit.basic", "edit.color", "edit.crop", "edit.profile"],
  },
  advanced: {
    left: ["preset.browser"],
    right: [
      "edit.basic",
      "edit.color",
      "edit.crop",
      "edit.profile",
      "edit.curve",
      "edit.hsl",
      "edit.grading",
      "edit.detail",
      "edit.optics",
      "edit.mask",
    ],
  },
};

describe("PanelRegistry visible", () => {
  it.each(Object.keys(expected) as UiLevel[])(
    "TC-UNIT-UI-003, TC-UNIT-SHELL-002: level %s shows the expected panels",
    (level) => {
      const reg = sample();
      expect(reg.visible("edit", level, "left").map((d) => d.id)).toEqual(expected[level].left);
      expect(reg.visible("edit", level, "right").map((d) => d.id)).toEqual(expected[level].right);
    },
  );
});

describe("PanelRegistry oneclickControlCount", () => {
  it("TC-UNIT-SHELL-003: real-style edit registry counts 6 (≤ 8)", () => {
    const count = sample().oneclickControlCount("edit");
    expect(count).toBe(6);
    expect(count).toBeLessThanOrEqual(8);
  });

  it("TC-UNIT-SHELL-003: a registry with 9 oneclick controls counts 9", () => {
    const reg = createPanelRegistry();
    reg.register(panel({ id: "x", region: "right", minLevel: "oneclick", order: 0, oneclickControls: 9 }));
    expect(reg.oneclickControlCount("edit")).toBe(9);
  });

  it("panel without oneclickControls counts as 1", () => {
    const reg = createPanelRegistry();
    reg.register(panel({ id: "y", region: "left", minLevel: "oneclick", order: 0 }));
    expect(reg.oneclickControlCount("edit")).toBe(1);
  });
});

describe("PanelRegistry rules", () => {
  it("maxLevel hides a panel above that level", () => {
    const reg = createPanelRegistry();
    reg.register(panel({ id: "z", region: "right", minLevel: "oneclick", maxLevel: "basic", order: 0 }));
    expect(reg.visible("edit", "basic", "right").map((d) => d.id)).toEqual(["z"]);
    expect(reg.visible("edit", "advanced", "right")).toEqual([]);
  });

  it("rejects duplicate panel ids", () => {
    const reg = createPanelRegistry();
    reg.register(panel({ id: "dup", region: "left", minLevel: "oneclick", order: 0 }));
    expect(() => reg.register(panel({ id: "dup", region: "right", minLevel: "basic", order: 1 }))).toThrow(
      /duplicate panel id: dup/,
    );
  });
});
