import { describe, expect, it } from "vitest";
import { pseudo } from "./pseudo";

describe("vi-XA pseudo-locale", () => {
  // TC-UNIT-I18N-010
  it("expands the text by at least 40% and keeps the Vietnamese diacritics", () => {
    const src = "Đang xuất {done}/{total} ảnh...";
    const out = pseudo(src);
    expect(out.length).toBeGreaterThanOrEqual(Math.ceil(src.length * 1.4));
    expect(out).toContain("Đang xuất");
    expect(out).toContain("ảnh");
  });

  // TC-UNIT-I18N-010
  it("leaves ICU placeholders intact so the message still formats", () => {
    const out = pseudo("Đã xuất xong {total} ảnh.");
    expect(out).toContain("{total}");
  });
});
