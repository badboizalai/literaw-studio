// TC-UNIT-SET-004: registry order, hidden sections, and locale coverage of keywords and controls.
import { describe, expect, it } from "vitest";
import en from "../../../locales/en.json";
import vi from "../../../locales/vi.json";
import { builtinSections, createSettingsRegistry, type SettingsSection } from "../../src/lib/settings/registry";

const stub = () => Promise.resolve({} as never);
const section = (id: string, order: number, extra: Partial<SettingsSection> = {}): SettingsSection => ({
  id,
  order,
  titleKey: "common.settings.title",
  keywords: [],
  controls: [],
  component: stub,
  ...extra,
});
const at = (tree: unknown, key: string) =>
  key.split(".").reduce<unknown>((node, part) => (node as Record<string, unknown> | undefined)?.[part], tree);

describe("settings registry", () => {
  it("TC-UNIT-SET-004 lists by order and hides sections without a component or above the level", () => {
    const r = createSettingsRegistry();
    r.register(section("test.section", 50));
    r.register(section("updates", 90, { component: undefined }));
    r.register(section("first", 10));
    r.register(section("expert", 20, { minLevel: "advanced" }));
    expect(r.list("basic").map((s) => s.id)).toEqual(["first", "test.section"]);
    expect(r.list("advanced").map((s) => s.id)).toEqual(["first", "expert", "test.section"]);
  });

  it("TC-UNIT-SET-004 rejects a duplicate id or order", () => {
    const r = createSettingsRegistry();
    r.register(section("a", 10));
    expect(() => r.register(section("a", 20))).toThrow();
    expect(() => r.register(section("b", 10))).toThrow();
  });

  it("TC-UNIT-SET-004 built-in titles, keywords and controls exist in vi and en", () => {
    for (const locale of [vi, en])
      for (const s of builtinSections) {
        for (const key of [s.titleKey, ...s.keywords]) expect(at(locale, key), key).toEqual(expect.any(String));
        for (const control of s.controls)
          for (const field of ["label", "tooltip_short", "tooltip_long", "guide_anchor"])
            expect(at(locale, `${control}.${field}`), `${control}.${field}`).toEqual(expect.any(String));
      }
    expect(builtinSections.find((s) => s.id === "hints")!.controls).toHaveLength(2);
  });
});
