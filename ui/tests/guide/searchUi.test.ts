// TC-E2E-GUIDE-003 (component level)
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { searchGuide } from "../../src/lib/guide/search";
import { setLocale } from "../../src/lib/i18n";

vi.mock("../../src/lib/guide/search", () => ({ searchGuide: vi.fn() }));

const hits = Array.from({ length: 5 }, (_, i) => ({
  ref: `01-page#s${i}` as const,
  pageTitle: "Bài",
  sectionTitle: `Mục ${i}`,
  snippet: "cân bằng trắng <b>",
  score: 5 - i,
  highlights: [[0, 3], [9, 14]] as [number, number][],
}));

beforeEach(() => {
  vi.mocked(searchGuide).mockReset().mockImplementation(async (query) => (query.includes("zzz") ? [] : hits));
  vi.stubGlobal("fetch", vi.fn(async (url: string) => url.endsWith("toc.json")
    ? Response.json({ buildHash: "t", pages: [{ file: "01-page", title: "Bài", sections: [] }] })
    : new Response(hits.map((_, i) => `<h2 id="s${i}">Mục ${i}</h2>`).join(""))));
});
afterEach(async () => {
  cleanup();
  vi.unstubAllGlobals();
  await setLocale("vi");
});

async function openDrawer() {
  const view = render(AppShell);
  window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "01-page#s0" } }));
  await vi.dynamicImportSettled();
  await waitFor(() => expect(document.activeElement?.id).toBe("s0"));
  return { ...view, input: view.getByRole("combobox") as HTMLInputElement };
}
const type = (input: HTMLInputElement, value: string) => fireEvent.input(input, { target: { value } });
const status = () => document.querySelector("[data-guide-search] [aria-live]")?.textContent?.trim();

it("focuses the box with / and Ctrl+F, debounces, marks matches and opens a result by keyboard", async () => {
  const { input, getAllByRole, queryByRole } = await openDrawer();
  await fireEvent.keyDown(document.activeElement!, { key: "/" });
  expect(document.activeElement).toBe(input);
  document.getElementById("s0")!.focus();
  await fireEvent.keyDown(document.activeElement!, { key: "f", ctrlKey: true });
  expect(document.activeElement).toBe(input);

  await type(input, "can");
  await type(input, "can bang");
  expect(searchGuide).not.toHaveBeenCalled();
  await waitFor(() => expect(getAllByRole("option")).toHaveLength(5));
  expect(vi.mocked(searchGuide).mock.calls).toEqual([["can bang", { locale: "vi" }]]);
  expect(status()).toBe("5 kết quả");
  expect(input.getAttribute("aria-expanded")).toBe("true");
  const [first] = getAllByRole("option");
  expect([...first.querySelectorAll("mark")].map((m) => m.textContent)).toEqual(["cân", "trắng"]);
  expect(first.textContent).toContain("<b>");
  expect(first.querySelector("b")).toBeNull();

  const active = () => input.getAttribute("aria-activedescendant");
  await fireEvent.keyDown(input, { key: "ArrowUp" });
  expect(active()).toBe(getAllByRole("option")[4].id);
  await fireEvent.keyDown(input, { key: "ArrowDown" });
  await fireEvent.keyDown(input, { key: "ArrowDown" });
  expect(active()).toBe(getAllByRole("option")[1].id);
  expect(getAllByRole("option")[1].getAttribute("aria-selected")).toBe("true");
  await fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(document.activeElement?.id).toBe("s1"));
  expect(queryByRole("listbox")).toBeNull();
});

it("closes the list, then the drawer with Esc, and opens a clicked result", async () => {
  const { input, getAllByRole, queryByRole } = await openDrawer();
  input.focus();
  await type(input, "can");
  await waitFor(() => expect(getAllByRole("option")).toHaveLength(5));
  await fireEvent.keyDown(input, { key: "Escape" });
  expect(queryByRole("listbox")).toBeNull();
  expect(input.getAttribute("aria-expanded")).toBe("false");
  await fireEvent.keyDown(input, { key: "ArrowDown" });
  await fireEvent.click(getAllByRole("option")[2]);
  await waitFor(() => expect(document.activeElement?.id).toBe("s2"));
  await fireEvent.keyDown(input, { key: "Escape" });
  expect(document.querySelector("[data-guide-drawer]")).toBeNull();
});

it("announces no results and reruns the query in the new locale", async () => {
  const { input, queryByRole } = await openDrawer();
  input.focus();
  await type(input, "zzz");
  await waitFor(() => expect(status()).toBe("Không tìm thấy nội dung phù hợp."));
  expect(queryByRole("listbox")).toBeNull();
  await setLocale("en");
  await waitFor(() => expect(searchGuide).toHaveBeenLastCalledWith("zzz", { locale: "en" }));
});
