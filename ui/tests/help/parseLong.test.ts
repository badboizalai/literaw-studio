import { describe, expect, it } from "vitest";
import { parseLong } from "../../src/lib/help/parseLong";

const vi = { when: "Khi nào dùng", typical: "Giá trị thường dùng", pitfall: "Lưu ý" };
const en = { when: "When to use", typical: "Typical values", pitfall: "Watch out" };

// TC-UNIT-HELP-005
describe("parseLong", () => {
  it("splits the four sections in vi and en", () => {
    const rawVi = "Kéo vùng sáng. Khi nào dùng: trời gắt. Giá trị thường dùng: −30. Lưu ý: dễ bệt.";
    expect(parseLong(rawVi, vi)).toEqual({
      what: "Kéo vùng sáng.",
      when: "trời gắt.",
      typical: "−30.",
      pitfall: "dễ bệt.",
      unstructured: false,
      raw: rawVi,
    });
    const rawEn = "Recovers **highlights**.\nWHEN TO USE: harsh sun.\nTypical values: −30.\nRange.\nWatch out: flat.";
    expect(parseLong(rawEn, en)).toMatchObject({
      what: "Recovers **highlights**.",
      when: "harsh sun.",
      typical: "−30.\nRange.",
      pitfall: "flat.",
      unstructured: false,
    });
  });

  it.each([
    ["empty", ""],
    ["no label", "Chỉ là một đoạn văn."],
    ["label without colon", "A. Lưu ý dễ bệt."],
    ["label mid-sentence", "Hãy xem, lưu ý: đừng kéo quá."],
    ["wrong order", "A. Lưu ý: b. Khi nào dùng: c."],
  ])("%s → unstructured, whole text kept", (_name, raw) => {
    expect(parseLong(raw, vi)).toEqual({ what: raw, unstructured: true, raw });
  });

  it("leaves missing sections undefined", () => {
    const res = parseLong("A. Khi nào dùng: b. Lưu ý: c.", vi);
    expect(res).toMatchObject({ what: "A.", when: "b.", pitfall: "c." });
    expect(res.typical).toBeUndefined();
    expect(parseLong("Lưu ý: c.", vi)).toMatchObject({ what: "", pitfall: "c.", unstructured: false });
  });

  it("matches NFD text against NFC labels and returns NFC parts", () => {
    const raw = "Đầu. Khi nào dùng: tối.".normalize("NFD");
    expect(parseLong(raw, vi)).toMatchObject({ what: "Đầu.", when: "tối.", raw });
  });

  it("treats labels as literal text", () => {
    expect(parseLong("A. B (x): c.", { ...en, when: "B (x)" })).toMatchObject({ when: "c." });
  });
});
