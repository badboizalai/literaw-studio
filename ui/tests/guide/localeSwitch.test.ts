// TC-E2E-GUIDE-004 (component level)
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { setLocale } from "../../src/lib/i18n";

// jsdom has no layout: `data-y` is the position of a heading in the page, the article ends at 1000.
const pages: Record<string, string> = {
  "vi/01-mot": `<h2 id="truoc" data-y="0">Trước</h2>`,
  "vi/02-hai": `<h2 id="dau" data-y="0">Đầu</h2><h2 id="tong" data-y="100">Tông</h2><h2 id="cuoi" data-y="300">Cuối</h2>`,
  "en/01-mot": `<h2 id="truoc" data-y="0">Before</h2>`,
  "en/02-hai": `<h2 id="dau" data-y="0">Start</h2><h2 id="tong" data-y="150">Tone</h2><h2 id="cuoi" data-y="550">End</h2>`,
};
let scrollTop = 0;
const reading = () => document.getElementById("guide-reading")!;

beforeEach(() => {
  scrollTop = 0;
  vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(() => scrollTop);
  vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation((value) => { scrollTop = value; });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const y = this.getAttribute("data-y");
    const top = y === null ? 0 : Number(y) - scrollTop;
    return { top, bottom: this.tagName === "ARTICLE" ? 1000 - scrollTop : top } as DOMRect;
  });
  Element.prototype.scrollIntoView = function (this: Element) {
    scrollTop = Number(this.getAttribute("data-y") ?? 0);
  };
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    const [, , locale, kind, name] = url.split(/[/?]/);
    return kind === "toc.json"
      ? Response.json({ buildHash: "t", pages: ["01-mot", "02-hai"].map((file) => ({ file, title: file, sections: [] })) })
      : new Response(pages[`${locale}/${name.replace(".html", "")}`]);
  }));
});
afterEach(async () => {
  cleanup();
  vi.restoreAllMocks();
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  vi.unstubAllGlobals();
  await setLocale("vi");
});

const open = (anchor: string) => window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor } }));
const heading = () => document.activeElement?.textContent;

it("keeps the section, the offset ratio and the history when the locale changes", async () => {
  const view = render(AppShell);
  open("01-mot#truoc");
  await vi.dynamicImportSettled();
  await waitFor(() => expect(heading()).toBe("Trước"));
  open("02-hai#dau");
  await waitFor(() => expect(heading()).toBe("Đầu"));

  reading().scrollTop = 150; // a quarter into "tong" (100..300), past the opened anchor
  await setLocale("en");
  await waitFor(() => expect(heading()).toBe("Tone"));
  await waitFor(() => expect(scrollTop).toBe(250)); // 150 + 0.25 * 400

  await setLocale("vi");
  await waitFor(() => expect(heading()).toBe("Tông"));
  await waitFor(() => expect(scrollTop).toBe(150));

  await fireEvent.click(view.getByRole("button", { name: "Quay lại" }));
  await waitFor(() => expect(heading()).toBe("Trước"));
  expect(scrollTop).toBe(0);
});
