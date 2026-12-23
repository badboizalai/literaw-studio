// TC-UNIT-DEVUI-003 — bảng kind → control (control-mapping.md §1)
import { describe, expect, it } from "vitest";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import raw from "../fixtures/param_catalog.raw.json";

const catalog = raw as unknown as FactoryMeta[];
const meta = (path: string) => catalog.find((m) => m.path === path)!;
const synthetic = (extra: Partial<FactoryMeta>): FactoryMeta => ({ ...meta("/wb/mode"), ...extra });

describe("ControlFactory.describe", () => {
  it("float with range → bipolar slider", () => {
    expect(controlFactory.describe(meta("/exposure/ev"))).toMatchObject({
      kind: "slider", path: "/exposure/ev", toolKey: "edit.basic.exposure", minLevel: meta("/exposure/ev").tier,
      scale: "linear", min: -5, max: 5, step: 0.01, default: 0, neutral: 0, unit: "EV", bipolar: true,
    });
  });
  it("manifest scale is carried over; a neutral at the edge is not bipolar", () => {
    const d = controlFactory.describe(meta("/wb/temp_k"), { scale: "mired" });
    expect(d).toMatchObject({ kind: "slider", scale: "mired" });
    expect(controlFactory.describe(meta("/profile/intensity")).bipolar).toBe(true);
    expect(controlFactory.describe(meta("/geometry/crop/w")).bipolar).toBe(false);
  });
  it("bool → toggle, points → curve", () => {
    expect(controlFactory.describe(meta("/presence/skin_protect")).kind).toBe("toggle");
    expect(controlFactory.describe(synthetic({ kind: "points", default: [[0, 0], [1, 1]] })).kind).toBe("curve");
  });
  it("enum: ≤ 4 options → segmented, more → select, 2 + manifest toggle → toggle", () => {
    const d = controlFactory.describe(synthetic({ kind: "enum", options: ["a", "b", "c"] }));
    expect(d).toMatchObject({ kind: "segmented", options: ["a", "b", "c"] });
    expect(controlFactory.describe(synthetic({ kind: "enum", options: [1, 2, 3, 4, 5] })).kind).toBe("select");
    expect(controlFactory.describe(meta("/denoise/mode"), { kind: "toggle" }).kind).toBe("toggle");
  });
  it("string → resource picker", () => {
    expect(controlFactory.describe(meta("/profile/id"), { kind: "resource" }).kind).toBe("resource");
    expect(controlFactory.describe(synthetic({ kind: "string" })).kind).toBe("resource");
  });
  it("throws instead of guessing: missing range, enum without options, array", () => {
    expect(() => controlFactory.describe({ ...meta("/exposure/ev"), max: null })).toThrow("/exposure/ev");
    expect(() => controlFactory.describe(meta("/wb/mode"))).toThrow("/wb/mode");
    expect(() => controlFactory.describe(meta("/curve/parametric/splits"))).toThrow("splits");
  });
  it("describeWheel folds h/s/l into one control at the lowest tier", () => {
    const metas = ["h", "s", "l"].map((k) => meta(`/grading/shadows/${k}`));
    metas[1] = { ...metas[1], tier: "basic" };
    expect(controlFactory.describeWheel("/grading/shadows", metas, "edit.basic.exposure")).toMatchObject({
      kind: "wheel", path: "/grading/shadows", minLevel: "basic", default: { h: 0, s: 0, l: 0 }, bipolar: false,
    });
  });
});
