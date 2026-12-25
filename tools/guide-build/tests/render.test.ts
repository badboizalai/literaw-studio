// TC-UNIT-GUIDE-001
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { buildGuide } from "../src/build.ts";
import { checkAllowlist } from "../src/render/allowlist.ts";

const fixtures = fileURLToPath(new URL("fixtures/guide", import.meta.url));
const realGuide = fileURLToPath(new URL("../../../docs/05-ux/user-guide", import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), "guide-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const tree = (dir: string): Record<string, string> =>
  Object.fromEntries(
    readdirSync(dir, { recursive: true, withFileTypes: true })
      .filter((e) => e.isFile())
      .map((e) => join(e.parentPath, e.name))
      .sort()
      .map((p) => [p.slice(dir.length + 1), readFileSync(p, "base64")]),
  );

describe("TC-UNIT-GUIDE-001 build fixtures", () => {
  const out = join(tmp, "a");
  const { diagnostics } = buildGuide({ srcDir: fixtures, outDir: out });
  const read = (p: string) => readFileSync(join(out, p), "utf8");
  const one = read("vi/pages/01-mot.html");
  const two = read("vi/pages/02-hai.html");

  it("rewrites anchors and links", () => {
    expect(one).toContain('<h2 id="muc-dau">Mục đầu</h2>');
    expect(one).toContain('<h3 id="muc-sau">Mục sau</h3>');
    expect(one).toContain('href="#muc-sau"');
    expect(one).toContain('href="guide://02-hai#hai"');
    expect(one).toContain('href="guide://02-hai"');
    expect(one).toContain('href="guide:02-hai#hai"');
  });

  it("renders images, custom syntax, tables and code", () => {
    expect(one).toContain('<img src="/guide/media/anh.webp" alt="Ảnh thử" width="40" height="30" loading="lazy">');
    expect(one).toContain('<button type="button" data-guide-try="develop.tone.exposure"></button>');
    expect(one).toContain('<div data-guide-shortcuts="edit"></div>');
    expect(one).toMatch(/<section data-guide-recipe="tone_kem">\s*<p><strong>Công thức:<\/strong> Phơi sáng \+0\.3\.<\/p>\s*<\/section>/);
    expect(one).toMatch(/<blockquote>\s*<p>Trích dẫn thường\./);
    expect(one).toContain('<th scope="col">Phải</th>');
    expect(one).toContain('<ol start="3">');
    expect(one).toContain("<pre><code>a &lt; b\n</code></pre>");
    expect(one).not.toContain("style=");
  });

  it("drops raw HTML, unsafe links and bad images, and reports them with file:line", () => {
    expect(two).not.toMatch(/<script|<img[^>]*onerror|javascript:[^<]*"|<a |href=/);
    expect(two).not.toContain('src="https');
    const found = diagnostics.filter((d) => d.file === "vi/02-hai.md").map((d) => `${d.code}:${d.line}`);
    expect(found).toEqual(
      expect.arrayContaining([
        "GUIDE-RAW-HTML:8",
        "GUIDE-RAW-HTML:10",
        "GUIDE-LINK-EXTERNAL:12",
        "GUIDE-LINK:12",
        "GUIDE-IMG:14",
        "GUIDE-ANCHOR-MISSING:16",
      ]),
    );
    expect(found.filter((f) => f === "GUIDE-LINK-EXTERNAL:12")).toHaveLength(3);
    expect(found.filter((f) => f === "GUIDE-IMG:14")).toHaveLength(3);
    expect(diagnostics.filter((d) => d.file === "vi/01-mot.md")).toEqual([]);
  });

  it("writes toc with sections, and vi fallback entries for en", () => {
    const vi = JSON.parse(read("vi/toc.json"));
    const en = JSON.parse(read("en/toc.json"));
    expect(vi.locale).toBe("vi");
    expect(vi.buildHash).toMatch(/^[0-9a-f]{16}$/);
    expect(vi.pages.map((p: { file: string }) => p.file)).toEqual(["01-mot", "02-hai"]);
    expect(vi.pages[0]).toMatchObject({ title: "Bài một", order: 1, keywords: ["một", "hai"], localeStatus: "done" });
    expect(vi.pages[0].sections.map((s: { id: string; level: number }) => [s.id, s.level])).toEqual([["muc-dau", 2], ["muc-sau", 3]]);
    expect(vi.pages[0].htmlBytes).toBe(Buffer.byteLength(one));
    expect(vi.pages[1].localeStatus).toBe("draft");
    expect(en.pages.map((p: { fallbackFrom?: string }) => p.fallbackFrom)).toEqual([undefined, "vi"]);
    expect(Object.keys(tree(out))).toContain("media/anh.webp");
  });

  it("is byte-for-byte deterministic", () => {
    buildGuide({ srcDir: fixtures, outDir: join(tmp, "b") });
    expect(tree(join(tmp, "b"))).toEqual(tree(out));
  });
});

describe("TC-UNIT-GUIDE-001 allowlist", () => {
  it.each([
    "<script>x</script>",
    '<img src="/guide/media/a.webp" onerror="x">',
    '<a href="javascript:x">x</a>',
    '<img src="https://e.com/a.webp">',
    '<p style="x">x</p>',
    "<h4>x</h4>",
    "<!-- x -->",
    "<p/onclick=x>",
  ])("rejects %s", (html) => expect(checkAllowlist(html)).not.toEqual([]));

  it("accepts escaped text", () => expect(checkAllowlist("<p>&lt;script&gt; onerror=1</p><br>")).toEqual([]));
});

describe("TC-UNIT-GUIDE-001 real guide", () => {
  it("builds with no forbidden markup", () => {
    const out = join(tmp, "real");
    buildGuide({ srcDir: realGuide, outDir: out });
    for (const locale of ["vi", "en"]) {
      const pages = readdirSync(join(out, locale, "pages"));
      expect(pages.length).toBeGreaterThan(0);
      for (const page of pages) {
        const html = readFileSync(join(out, locale, "pages", page), "utf8");
        expect(html, page).not.toMatch(/<script|\son[a-z]+=|style=|javascript:/);
      }
    }
  });
});
