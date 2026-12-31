// TC-UNIT-DEVUI-009 — toàn bộ lưới pos↔value; 80 % ≈ 12000 K (control-mapping.md §2)
import { describe, expect, it } from "vitest";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import { makeScale } from "../../src/lib/develop/controls/scales";
import raw from "../fixtures/param_catalog.raw.json";

const catalog = raw as unknown as FactoryMeta[];
// The grain seed is a u32 with no control (i18n null, CHG-0097): not a slider, and 2^32 grid values.
const numeric = catalog.filter((m) => m.min != null && m.max != null && m.step != null && m.path !== "/effects/grain/seed");
const temp = makeScale(controlFactory.describe(catalog.find((m) => m.path === "/wb/temp_k")!, { scale: "mired" }));

describe("makeScale", () => {
  it.each(numeric.map((m) => [m.path, m] as const))("round-trips every grid value of %s", (path, m) => {
    const s = makeScale(controlFactory.describe(m, path === "/wb/temp_k" ? { scale: "mired" } : {}));
    const n = Math.round((m.max! - m.min!) / m.step!);
    const bad: number[] = [];
    let previous = -1;
    for (let i = 0; i <= n; i++) {
      const v = Number((m.min! + i * m.step!).toFixed(6));
      const pos = s.toPos(v);
      if (s.fromPos(pos) !== v || pos <= previous || pos < 0 || pos > 1) bad.push(v);
      previous = pos;
    }
    expect(bad).toEqual([]);
  });
  it("mired: 80 % of travel is 12000 K, ends are the range", () => {
    expect(temp.fromPos(0.8)).toBe(12000);
    expect(temp.toPos(12000)).toBeCloseTo(0.8, 12);
    expect([temp.fromPos(0), temp.fromPos(1)]).toEqual([2000, 50000]);
    expect([temp.toPos(2000), temp.toPos(50000)]).toEqual([0, 1]);
  });
  it("clamps out-of-range input", () => {
    expect([temp.fromPos(-1), temp.fromPos(2), temp.toPos(1000), temp.toPos(99999)]).toEqual([2000, 50000, 0, 1]);
  });
});
