import { describe, expect, it } from "vitest";
import { formatBytes, formatDate, formatNumber } from "./format";

describe("Intl formatters", () => {
  // TC-UNIT-I18N-004
  it("formats numbers and dates per locale (AC-F05-14)", () => {
    expect(formatNumber(1234.5, "vi-VN")).toBe("1.234,5");
    expect(formatNumber(1234.5, "en-US")).toBe("1,234.5");
    expect(formatDate(new Date(2026, 2, 1), "vi-VN")).toBe("01/03/2026");
    expect(formatDate(new Date(2026, 2, 1), "en-US")).toBe("03/01/2026");
  });

  it("formats byte sizes base 1024 and keeps unit labels untranslated", () => {
    expect(formatBytes(1536, "vi-VN")).toBe("1,5 KB");
    expect(formatBytes(1536, "en-US")).toBe("1.5 KB");
  });
});
