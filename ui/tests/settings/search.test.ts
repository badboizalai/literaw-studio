// TC-UNIT-SET-003: diacritic-free vi/en search, within 100 ms (AC-U09-04).
import { describe, expect, it } from "vitest";
import { builtinSections, createSettingsRegistry } from "../../src/lib/settings/registry";

const stub = () => Promise.resolve({} as never);
const registry = createSettingsRegistry();
builtinSections.forEach((s) => registry.register({ ...s, component: stub }));
const ids = (q: string) => [...new Set(registry.search(q).map((h) => h.sectionId))];

describe("settings search", () => {
  it("TC-UNIT-SET-003 finds vi text without diacritics and en keywords", () => {
    expect(ids("bo nho dem")[0]).toBe("storage");
    expect(ids("BỘ NHỚ ĐỆM")[0]).toBe("storage");
    expect(ids("shortcut")[0]).toBe("shortcuts");
    expect(ids("zzzz")).toEqual([]);
    expect(ids("   ")).toEqual([]);
  });

  it("TC-UNIT-SET-003 matches control labels and descriptions", () => {
    expect(registry.search("do tre goi y")[0]).toMatchObject({
      sectionId: "hints",
      control: "common.settings.tooltip_delay",
    });
    expect(registry.search("interface language").some((h) => h.control === "common.settings.language_picker")).toBe(true);
  });

  it("TC-UNIT-SET-003 skips sections without a component and answers within 100 ms", () => {
    expect(createSettingsRegistry().search("shortcut")).toEqual([]);
    const from = performance.now();
    registry.search("a");
    expect(performance.now() - from).toBeLessThan(100);
  });
});
