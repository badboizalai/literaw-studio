// TC-UNIT-UI-005, TC-UNIT-GUIDE-004
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { fold } from "../../../ui/src/lib/text/fold.ts";
import { buildGuide } from "../src/build.ts";
import {
  buildSearchIndex,
  extractSearchDocs,
  loadSearchIndex,
  searchGuideIndex,
  type IndexDoc,
} from "../src/index.ts";

interface GoldenQuery {
  query: string;
  expected: string[];
  kind: string;
}

const realGuide = fileURLToPath(new URL("../../../docs/05-ux/user-guide", import.meta.url));
const queriesVi: GoldenQuery[] = JSON.parse(readFileSync(new URL("queries.vi.json", import.meta.url), "utf8"));
const queriesEn: GoldenQuery[] = JSON.parse(readFileSync(new URL("queries.en.json", import.meta.url), "utf8"));

const tmp = mkdtempSync(join(tmpdir(), "guide-search-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const out = join(tmp, "out");
buildGuide({ srcDir: realGuide, outDir: out });

const viJson = readFileSync(join(out, "vi", "search-index.json"), "utf8");
const enJson = readFileSync(join(out, "en", "search-index.json"), "utf8");
const viIndex = loadSearchIndex(viJson, "vi");
const enIndex = loadSearchIndex(enJson, "en");

describe("TC-UNIT-UI-005 fold, ranking, prefix, fuzzy, and phrase search", () => {
  it("uses shared U01 fold() for NFC, NFD, đ/Đ and case", () => {
    expect(fold("MÀU DA")).toBe("mau da");
    expect(fold("Đường cong")).toBe("duong cong");
    expect(fold("đ".normalize("NFD"))).toBe("d");
    expect(fold("phơi sáng".normalize("NFD"))).toBe("phoi sang");
  });

  it("satisfies AC-U06-05 Vietnamese queries", () => {
    const r1 = searchGuideIndex(viIndex, "mau da");
    const r2 = searchGuideIndex(viIndex, "MÀU DA");
    const r3 = searchGuideIndex(viIndex, "màu da");
    expect(r1.length).toBeGreaterThan(0);
    expect(r1[0].id).toBe(r2[0].id);
    expect(r1[0].id).toBe(r3[0].id);
    expect(r1[0].id).toMatch(/^(06-retouch-da|04-mau-sac-hsl-color-grading)#/);

    expect(searchGuideIndex(viIndex, "duong cong")[0].id).toBe("04-mau-sac-hsl-color-grading#duong-cong");
    expect(searchGuideIndex(viIndex, "đường cong")[0].id).toBe("04-mau-sac-hsl-color-grading#duong-cong");

    expect(searchGuideIndex(viIndex, "phoi sang")[0].id).toBe("03-chinh-sua-co-ban#phoi-sang-va-tone");
    expect(searchGuideIndex(viIndex, "phơi sán")[0].id).toBe("03-chinh-sua-co-ban#phoi-sang-va-tone");

    // "dd" must not falsely match "đ"
    const ddHits = searchGuideIndex(viIndex, "dd");
    expect(ddHits.some((h) => h.id === "04-mau-sac-hsl-color-grading#duong-cong")).toBe(false);
    expect(ddHits.some((h) => h.id === "06-retouch-da#da-nang-cao")).toBe(false);

    // Quoted phrase only returns sections containing the folded phrase
    const phraseHits = searchGuideIndex(viIndex, '"vùng sáng"');
    expect(phraseHits.length).toBeGreaterThan(0);
    for (const hit of phraseHits) {
      const hay = fold(`${hit.title ?? ""} ${hit.snippetSrc ?? ""}`).replace(/\s+/g, " ");
      expect(hay).toContain("vung sang");
    }
  });

  it("ranks title (x3) > keywords (x2) > body (x1) and ignores locale stop-words", () => {
    const docs: IndexDoc[] = [
      { id: "a#body", title: "Khác", pageTitle: "P", keywords: "khac", body: "chỉnh bokeh mượt mà", snippetSrc: "chỉnh bokeh mượt mà" },
      { id: "a#kw", title: "Khác nữa", pageTitle: "P", keywords: "bokeh", body: "nội dung chung", snippetSrc: "nội dung chung" },
      { id: "a#title", title: "Hiệu ứng bokeh", pageTitle: "P", keywords: "khac", body: "nội dung chung", snippetSrc: "nội dung chung" },
    ];
    const idx = buildSearchIndex(docs, "vi");
    expect(searchGuideIndex(idx, "bokeh").map((h) => h.id)).toEqual(["a#title", "a#kw", "a#body"]);
    expect(searchGuideIndex(idx, "là và của cho")).toEqual([]);
  });

  it("applies fuzzy edit distance 1 only for terms >= 5 chars and falls back AND -> OR", () => {
    const docs: IndexDoc[] = [
      { id: "a#short", title: "Màu da", pageTitle: "P", keywords: "", body: "da đẹp", snippetSrc: "da đẹp" },
      { id: "a#long", title: "Khử nhiễu nâng cao", pageTitle: "P", keywords: "", body: "giảm hạt ảnh tối", snippetSrc: "giảm hạt ảnh tối" },
    ];
    const idx = buildSearchIndex(docs, "vi");
    // 1-char typo on 5-char term "nhieu" -> "nhieo" matches
    expect(searchGuideIndex(idx, "nhieo").map((h) => h.id)).toContain("a#long");
    // 1-char typo on 3-char term "mau" -> "max" does NOT fuzzy-match
    expect(searchGuideIndex(idx, "max")).toEqual([]);
    // AND -> OR fallback when no doc matches all terms
    expect(searchGuideIndex(idx, "bokeh khongtontai nhieu").map((h) => h.id)).toContain("a#long");
  });

  it("extracts plain text <= 4000 chars and strips markdown/custom markers", () => {
    const longBody = `## Mục thử {#muc-thu}\n\nĐoạn **đậm** [[try:edit.tone.exposure]] và \`code\`.\n\n> Công thức {recipe=demo}\n\n${"a ".repeat(2500)}`;
    const docs = extractSearchDocs(longBody, { file: "01-demo", title: "Demo", keywords: ["k1"] });
    expect(docs).toHaveLength(1);
    expect(docs[0].id).toBe("01-demo#muc-thu");
    expect(docs[0].title).toBe("Mục thử");
    expect(docs[0].pageTitle).toBe("Demo");
    expect(docs[0].body.length).toBeLessThanOrEqual(4000);
    expect(docs[0].snippetSrc).toBe(docs[0].body);
    expect(docs[0].body).not.toContain("[[try:");
    expect(docs[0].body).not.toContain("{recipe=");
  });
});

describe("TC-UNIT-GUIDE-004 build output and golden queries (vi / en)", () => {
  it("writes valid serialized search-index.json <= 1 MB per locale with stored fields", () => {
    expect(Buffer.byteLength(viJson)).toBeGreaterThan(0);
    expect(Buffer.byteLength(viJson)).toBeLessThanOrEqual(1024 * 1024);
    expect(Buffer.byteLength(enJson)).toBeGreaterThan(0);
    expect(Buffer.byteLength(enJson)).toBeLessThanOrEqual(1024 * 1024);

    const hit = searchGuideIndex(viIndex, "đường cong")[0];
    expect(hit.title).toBe("Đường cong");
    expect(hit.pageTitle).toBe("Màu sắc");
    expect(typeof hit.snippetSrc).toBe("string");
    expect(hit.snippetSrc.length).toBeGreaterThan(0);
  });

  it("has >= 30 vi golden queries and matches every one in top-3", () => {
    expect(queriesVi.length).toBeGreaterThanOrEqual(30);
    for (const q of queriesVi) {
      const top3 = searchGuideIndex(viIndex, q.query, 3).map((h) => h.id);
      expect(
        top3.some((id) => q.expected.includes(id)),
        `vi query "${q.query}" (${q.kind}) got [${top3.join(", ")}], expected one of [${q.expected.join(", ")}]`,
      ).toBe(true);
    }
  });

  it("has >= 10 en golden queries (existing en files only) and matches every one in top-3", () => {
    expect(queriesEn.length).toBeGreaterThanOrEqual(10);
    for (const q of queriesEn) {
      const top3 = searchGuideIndex(enIndex, q.query, 3).map((h) => h.id);
      expect(
        top3.some((id) => q.expected.includes(id)),
        `en query "${q.query}" (${q.kind}) got [${top3.join(", ")}], expected one of [${q.expected.join(", ")}]`,
      ).toBe(true);
    }
  });
});
