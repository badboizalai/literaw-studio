// TC-UNIT-DEVUI-007 — parse vi/en, kẹp, invalid; định dạng theo locale (control-mapping.md §4, §7)
import { describe, expect, it } from "vitest";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import { formatNumeric, parseNumeric } from "../../src/lib/develop/controls/numeric";
import raw from "../fixtures/param_catalog.raw.json";

const d = (path: string) =>
  controlFactory.describe((raw as unknown as FactoryMeta[]).find((m) => m.path === path)!);
const ev = d("/exposure/ev");

describe("parseNumeric", () => {
  it.each([
    ["0,35", 0.35], ["0.35", 0.35], [" +1,5 ", 1.5], ["−2", -2], ["-2", -2], ["0,357", 0.36],
  ])("accepts %j", (input, value) => {
    expect(parseNumeric(input, ev)).toEqual({ ok: true, value, clamped: false });
  });
  it("clamps out of range", () => {
    expect(parseNumeric("7", ev)).toEqual({ ok: true, value: 5, clamped: true });
    expect(parseNumeric("−9", ev)).toEqual({ ok: true, value: -5, clamped: true });
  });
  it.each(["", "abc", "1,2,3", "1.234,5", "1 000", "1e3", ",5", "5,", "--1", "0,35 EV"])("rejects %j", (input) => {
    expect(parseNumeric(input, ev)).toEqual({ ok: false, reason: "invalid" });
  });
});

describe("formatNumeric", () => {
  it("uses the decimals of step and the locale separator", () => {
    expect(formatNumeric(0.35, ev, "vi-VN")).toBe("0,35 EV");
    expect(formatNumeric(0.35, ev, "en-US")).toBe("0.35 EV");
    expect(formatNumeric(-1, ev, "vi-VN")).toBe("−1,00 EV");
    expect(formatNumeric(-0, ev, "en-US")).toBe("0.00 EV");
  });
  it("appends the untranslated unit", () => {
    expect(formatNumeric(5500, d("/wb/temp_k"), "vi-VN")).toBe("5.500 K");
    expect(formatNumeric(5500, d("/wb/temp_k"), "en-US")).toBe("5,500 K");
    expect(formatNumeric(50, d("/profile/intensity"), "en-US")).toBe("50%");
    expect(formatNumeric(-12.5, d("/geometry/crop/angle"), "vi-VN")).toBe("−12,50°");
    expect(formatNumeric(10, d("/tone/contrast"), "en-US")).toBe("10");
  });
});
