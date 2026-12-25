// TC-UNIT-GUIDE-002, TC-UNIT-GUIDE-008
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { runCli } from "../src/cli.ts";
import { lintGuide } from "../src/lint/lint.ts";
import { buildReport, toMarkdown, writeReport } from "../src/report.ts";

const fixtureWebp = fileURLToPath(new URL("fixtures/guide/media/anh.webp", import.meta.url));
const realGuide = fileURLToPath(new URL("../../../docs/05-ux/user-guide", import.meta.url));
const realLocales = fileURLToPath(new URL("../../../locales", import.meta.url));

const tmp = mkdtempSync(join(tmpdir(), "guide-lint-"));
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

function makeFixture(name: string, files: Record<string, string | Buffer>): string {
  const dir = join(tmp, name);
  rmSync(dir, { recursive: true, force: true });
  for (const [rel, content] of Object.entries(files)) {
    const full = join(dir, rel);
    mkdirSync(join(full, ".."), { recursive: true });
    writeFileSync(full, content);
  }
  return dir;
}

const validWebp = readFileSync(fixtureWebp);

describe("TC-UNIT-GUIDE-002 core lint rules", () => {
  it("reports all 5 AC-U06-02 errors with exact codes and file:line", () => {
    const srcDir = makeFixture("ac-u06-02", {
      "media/anh.webp": validWebp,
      "vi/01-loi.md": [
        "---",
        "title: Trang lỗi",
        "keywords: [loi, test]",
        "---",
        "# Tiêu đề",
        "",
        "## Mục thiếu anchor",
        "",
        "## Trùng một {#trung}",
        "Nội dung.",
        "",
        "## Trùng hai {#trung}",
        "Xem [liên kết hỏng](03-chinh-sua-co-ban.md#khong-co).",
        "",
        "![](media/anh.webp)",
      ].join("\n"),
      "en/01-loi.md": [
        "---",
        "title: Error page",
        "order: 1",
        "keywords: [err, test]",
        "---",
        "# Title",
        "",
        "## Section {#trung}",
        "Body.",
      ].join("\n"),
    });

    const res = lintGuide({ srcDir });
    const errors = res.diagnostics.filter((d) => d.level === "error");
    expect(errors.map((d) => `${d.code}@${d.file}:${d.line}`)).toEqual(
      expect.arrayContaining([
        "GUIDE-FM@vi/01-loi.md:1",
        "GUIDE-ANCHOR-MISSING@vi/01-loi.md:7",
        "GUIDE-ANCHOR-DUP@vi/01-loi.md:12",
        "GUIDE-LINK@vi/01-loi.md:13",
        "GUIDE-IMG@vi/01-loi.md:15",
      ]),
    );
    expect(errors).toHaveLength(5);
    expect(res.hasErrors).toBe(true);
  });

  it("validates front-matter schema, filename pattern, and duplicate order per locale", () => {
    const srcDir = makeFixture("fm-rules", {
      "vi/bad-name.md": [
        "---",
        "title: Hợp lệ",
        "order: 1",
        "keywords: [ab]",
        "---",
        "## Mục {#muc}",
      ].join("\n"),
      "vi/01-extra.md": [
        "---",
        `title: ${"a".repeat(61)}`,
        "order: 1",
        "keywords: [x]",
        "extra_key: nope",
        "---",
        "## Mục {#muc}",
      ].join("\n"),
      "vi/02-dup-order.md": [
        "---",
        "title: Trùng thứ tự",
        "order: 1",
        "keywords: [hop-le]",
        "---",
        "## Mục {#muc}",
      ].join("\n"),
    });

    const res = lintGuide({ srcDir });
    const fm = res.diagnostics.filter((d) => d.code === "GUIDE-FM");
    expect(fm.some((d) => d.file === "vi/bad-name.md")).toBe(true);
    expect(fm.some((d) => d.file === "vi/01-extra.md" && d.message.includes("extra_key"))).toBe(true);
    expect(fm.some((d) => d.file === "vi/01-extra.md" && d.message.includes("title"))).toBe(true);
    expect(fm.some((d) => d.file === "vi/01-extra.md" && d.message.includes("keywords"))).toBe(true);
    expect(fm.some((d) => d.file === "vi/02-dup-order.md" && d.message.includes("order"))).toBe(true);
  });

  it("checks internal links including en fallback to vi, external links, raw HTML, and image size > 200 KB", () => {
    // Valid WebP header padded past 200 KiB
    const hugeWebp = Buffer.concat([validWebp, Buffer.alloc(210 * 1024)]);
    const srcDir = makeFixture("links-img-html", {
      "media/anh.webp": validWebp,
      "media/huge.webp": hugeWebp,
      "vi/01-mot.md": [
        "---",
        "title: Một",
        "order: 1",
        "keywords: [mot, bai]",
        "---",
        "## Đầu {#dau}",
        "Tốt: [nội bộ](#dau), [tệp khác](02-hai.md#hai), [guide](guide://02-hai#hai).",
        "",
        "Hỏng: [thiếu](#khong-ton-tai), [ngoài](https://example.com), [js](javascript:alert(1)).",
        "",
        "HTML: <span>thô</span>",
        "",
        "![Ảnh lớn](media/huge.webp)",
      ].join("\n"),
      "vi/02-hai.md": [
        "---",
        "title: Hai",
        "order: 2",
        "keywords: [hai, bai]",
        "---",
        "## Hai {#hai}",
        "Nội dung.",
      ].join("\n"),
      "en/01-mot.md": [
        "---",
        "title: One",
        "order: 1",
        "keywords: [one, page]",
        "---",
        "## First {#dau}",
        "Fallback ok: [two](02-hai.md#hai). Broken: [missing](02-hai.md#nope).",
      ].join("\n"),
    });

    const res = lintGuide({ srcDir });
    const errs = res.diagnostics.filter((d) => d.level === "error").map((d) => `${d.code}@${d.file}:${d.line}`);
    expect(errs).toEqual(
      expect.arrayContaining([
        "GUIDE-LINK@vi/01-mot.md:9",
        "GUIDE-LINK-EXTERNAL@vi/01-mot.md:9",
        "GUIDE-RAW-HTML@vi/01-mot.md:11",
        "GUIDE-IMG@vi/01-mot.md:13",
        "GUIDE-LINK@en/01-mot.md:7",
      ]),
    );
    // Valid fallback link in en/01-mot.md must NOT trigger an error (only 1 GUIDE-LINK on line 7)
    expect(errs.filter((e) => e === "GUIDE-LINK@en/01-mot.md:7")).toHaveLength(1);
    expect(errs.filter((e) => e.startsWith("GUIDE-LINK@vi/01-mot.md:7"))).toHaveLength(0);
  });
});

describe("TC-UNIT-GUIDE-008 parity, count, tooltip depth, size, report and CLI", () => {
  it("switches GUIDE-PARITY, GUIDE-COUNT, and GUIDE-TOOLTIP-DEPTH from warn to error at --sprint S8", () => {
    const srcDir = makeFixture("s8-thresholds", {
      "vi/01-mot.md": [
        "---",
        "title: Một",
        "order: 1",
        "keywords: [mot, bai]",
        "---",
        "## Mục một {#muc-mot}",
        "Ngắn.",
        "## Mục hai {#muc-hai}",
        "Ngắn.",
      ].join("\n"),
      "vi/02-hai.md": [
        "---",
        "title: Hai",
        "order: 2",
        "keywords: [hai, bai]",
        "---",
        "## Mục ba {#muc-ba}",
        "Nội dung đủ dài ".repeat(20),
      ].join("\n"),
      "en/01-mot.md": [
        "---",
        "title: One",
        "order: 1",
        "keywords: [one, page]",
        "---",
        "## Section one {#muc-mot}",
        "Short.",
      ].join("\n"),
      "en/99-extra.md": [
        "---",
        "title: Extra",
        "order: 99",
        "keywords: [extra, file]",
        "---",
        "## Extra {#extra}",
        "Extra.",
      ].join("\n"),
    });
    const localesDir = makeFixture("s8-locales", {
      "vi.json": JSON.stringify({
        edit: {
          a: { label: "A", guide_anchor: "01-mot#muc-mot" },
          b: { label: "B", guide_anchor: "02-hai#muc-ba" },
        },
      }),
    });

    const s6 = lintGuide({ srcDir, localesDir, sprint: "S6" });
    expect(s6.hasErrors).toBe(false);
    const s6Codes = new Set(s6.diagnostics.map((d) => `${d.level}:${d.code}`));
    expect(s6Codes).toContain("warn:GUIDE-PARITY");
    expect(s6Codes).toContain("warn:GUIDE-COUNT");
    expect(s6Codes).toContain("warn:GUIDE-TOOLTIP-DEPTH");

    const s8 = lintGuide({ srcDir, localesDir, sprint: "S8" });
    expect(s8.hasErrors).toBe(true);
    const s8Codes = new Set(s8.diagnostics.map((d) => `${d.level}:${d.code}`));
    expect(s8Codes).toContain("error:GUIDE-PARITY");
    expect(s8Codes).toContain("error:GUIDE-COUNT");
    expect(s8Codes).toContain("error:GUIDE-TOOLTIP-DEPTH");
    expect(s8.metrics.viArticles).toBe(3);
    expect(s8.metrics.tooltipDepth.total).toBe(2);
    expect(s8.metrics.tooltipDepth.deep).toBe(1);
    expect(s8.metrics.parity.missingFiles).toEqual(["02-hai.md"]);
    expect(s8.metrics.parity.extraEnFiles).toEqual(["99-extra.md"]);
    expect(s8.metrics.parity.missingAnchors["01-mot.md"]).toEqual(["muc-hai"]);
  });

  it("enforces GUIDE-SIZE for search-index.json (> 1 MB) and total guide size (> 15 MB)", () => {
    const srcDir = makeFixture("size-src", {
      "vi/01-mot.md": [
        "---",
        "title: Một",
        "order: 1",
        "keywords: [mot, bai]",
        "---",
        "## Mục {#muc}",
        "Nội dung.",
      ].join("\n"),
    });
    const outDir = makeFixture("size-out", {
      "vi/search-index.json": "x".repeat(2048),
    });

    const overIndex = lintGuide({ srcDir, outDir, maxSearchIndexBytes: 1024, maxTotalBytes: 100_000 });
    expect(overIndex.diagnostics.some((d) => d.code === "GUIDE-SIZE" && d.level === "error" && d.file.includes("search-index.json"))).toBe(true);

    const overTotal = lintGuide({ srcDir, outDir, maxSearchIndexBytes: 10_000, maxTotalBytes: 100 });
    expect(overTotal.diagnostics.some((d) => d.code === "GUIDE-SIZE" && d.level === "error")).toBe(true);
  });

  it("writes guide-coverage.json and guide-coverage.md via report and CLI --json/--report/--sprint", () => {
    const srcDir = makeFixture("cli-ok", {
      "vi/01-mot.md": [
        "---",
        "title: Một",
        "order: 1",
        "keywords: [mot, bai]",
        "---",
        "## Mục {#muc}",
        "Nội dung dài ".repeat(25),
      ].join("\n"),
      "en/01-mot.md": [
        "---",
        "title: One",
        "order: 1",
        "keywords: [one, page]",
        "---",
        "## Section {#muc}",
        "Long content ".repeat(25),
      ].join("\n"),
    });
    const localesDir = makeFixture("cli-locales", {
      "vi.json": JSON.stringify({ edit: { a: { label: "A", guide_anchor: "01-mot#muc" } } }),
    });
    const reportDir = join(tmp, "report-out");

    const res = lintGuide({ srcDir, localesDir, sprint: "S6" });
    const rep = writeReport(res, reportDir);
    expect(rep.pass).toBe(true);
    expect(existsSync(join(reportDir, "guide-coverage.json"))).toBe(true);
    expect(existsSync(join(reportDir, "guide-coverage.md"))).toBe(true);
    expect(toMarkdown(buildReport(res))).toContain("Guide coverage");

    // CLI --json exits 0 on S6 (only GUIDE-COUNT warn)
    const outS6: string[] = [];
    const codeS6 = runCli(
      ["lint", "--json", "--report", "--out", join(tmp, "cli-report"), "--src", srcDir, "--locales", localesDir, "--sprint", "S6"],
      { stdout: (s) => outS6.push(s), stderr: () => {} },
    );
    expect(codeS6).toBe(0);
    expect(existsSync(join(tmp, "cli-report", "guide-coverage.json"))).toBe(true);
    const parsed = JSON.parse(outS6.join("\n")) as Array<{ code: string; level: string }>;
    expect(parsed.some((d) => d.code === "GUIDE-COUNT" && d.level === "warn")).toBe(true);

    // CLI --sprint S8 exits 1 because viArticles (1) < 40
    const outS8: string[] = [];
    const codeS8 = runCli(
      ["lint", "--json", "--src", srcDir, "--locales", localesDir, "--sprint", "S8"],
      { stdout: (s) => outS8.push(s), stderr: () => {} },
    );
    expect(codeS8).toBe(1);
  });

  it("produces metrics on the real user guide (>= 40 vi H2 articles)", () => {
    const res = lintGuide({ srcDir: realGuide, localesDir: realLocales, sprint: "S6" });
    expect(res.metrics.viArticles).toBeGreaterThanOrEqual(40);
    expect(res.metrics.tooltipDepth.total).toBeGreaterThan(0);
    expect(res.hasErrors).toBe(false);
    expect(res.diagnostics.some((d) => d.code === "GUIDE-ANCHOR-MISSING")).toBe(false);
  });
});
