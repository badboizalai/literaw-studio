// TC-UNIT-GUIDE-003
import { afterEach, expect, it, vi } from "vitest";
import { createGuideAssets } from "../../src/lib/guide/guideAssets";
import { HOME_ANCHOR } from "../../src/lib/guide/moduleAnchors";

afterEach(() => vi.restoreAllMocks());

it("falls back for missing en pages and anchors, and reports missing vi anchors", async () => {
  const viPages = [
    { file: "00-gioi-thieu", localeStatus: "done" },
    { file: "01-mot", localeStatus: "done" },
    { file: "02-hai", localeStatus: "done" },
  ];
  const fetcher = vi.fn(async (url: string) => {
    if (url.endsWith("toc.json")) return Response.json({
      buildHash: "test",
      pages: url.includes("/en/")
        ? [{ ...viPages[1], localeStatus: "draft" }, { ...viPages[2], fallbackFrom: "vi" }]
        : viPages,
    });
    if (url.includes("00-gioi-thieu")) return new Response('<h2 id="ve-app">Giới thiệu</h2>');
    return new Response(url.includes("/en/") ? '<h2 id="intro">Intro</h2>' : '<h2 id="phan">Phần</h2>');
  });
  const assets = createGuideAssets(fetcher);
  expect(await assets.resolve("en", "01-mot#intro")).toMatchObject({ locale: "en", draft: true });
  expect(await assets.resolve("en", "01-mot#phan")).toMatchObject({ locale: "vi", fallback: true });
  expect(await assets.resolve("en", "02-hai#phan")).toMatchObject({ locale: "vi", fallback: true });
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  expect(await assets.resolve("en", "01-mot#missing")).toMatchObject({ ref: HOME_ANCHOR, missing: true });
  expect(warn).toHaveBeenCalledOnce();
  expect(fetcher.mock.calls.filter(([url]) => url.includes("/en/pages/"))).toHaveLength(1);
});
