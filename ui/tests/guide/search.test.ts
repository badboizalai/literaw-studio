// TC-UNIT-GUIDE-004
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import MiniSearch from "minisearch";
import { fold } from "../../src/lib/text/fold";

function serialize(entries: [string, string, string][]) {
  const index = new MiniSearch({
    fields: ["title", "keywords", "body"],
    storeFields: ["title", "pageTitle", "snippetSrc"],
    tokenize: (text) => fold(text).match(/[\p{L}\p{N}]+/gu) ?? [],
  });
  index.addAll(entries.map(([id, title, body]) => ({
    id, title, body, keywords: "", pageTitle: "Guide", snippetSrc: body,
  })));
  return JSON.stringify(index);
}

const entries: [string, string, string][] = [
  ["guide#nfc", "Tiêu đề", "🙂 Đường cong và vùng sáng"],
  ["guide#nfd", "Tiêu đề", "🙂 Đường cong".normalize("NFD")],
  ["guide#separate", "Vùng sáng", "Vùng tối, sau đó tăng sáng"],
  ["guide#late", "Tiêu đề", "X ".repeat(120) + "PHƠI SÁNG"],
  ["guide#english", "White balance", "Adjust white balance"],
];

const fetchIndex = vi.fn(async (url: string) => new Response(
  serialize(entries.filter(([id]) => id.endsWith("english") === url.includes("/en/"))),
));

let runGuideSearch: typeof import("../../src/lib/guide/guideSearch.worker").runGuideSearch;

beforeEach(async () => {
  vi.resetModules();
  fetchIndex.mockClear();
  vi.stubGlobal("fetch", fetchIndex);
  ({ runGuideSearch } = await import("../../src/lib/guide/guideSearch.worker"));
  expect(fetchIndex).not.toHaveBeenCalled();
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it.each([
  ["guide#nfc", "DUONG", "Đường", [3, 8]],
  ["guide#nfd", "đường".normalize("NFD"), "Đường".normalize("NFD"), [3, 11]],
  ["guide#nfc", "duo", "Đườ", [3, 6]],
])("maps %s / %s to original UTF-16 ranges", async (ref, query, original, range) => {
  const hits = await runGuideSearch(query);
  const hit = hits.find((result) => result.ref === ref);
  expect(hit?.highlights).toEqual([range]);
  expect(hit?.snippet.slice(...(range as [number, number]))).toBe(original);
});

it("filters quoted phrases against the body and retains the original accents", async () => {
  const hits = await runGuideSearch('"VÙNG SÁNG"');
  expect(hits.map(({ ref }) => ref)).toEqual(["guide#nfc"]);
  expect(hits[0].highlights.map(([start, end]) => hits[0].snippet.slice(start, end))).toEqual(["vùng sáng"]);
});

it("centers a bounded snippet on a later match and highlights the fuzzy term", async () => {
  const [hit] = await runGuideSearch("phoi sango", { limit: 1 });
  expect(hit).toMatchObject({ ref: "guide#late", sectionTitle: "Tiêu đề", pageTitle: "Guide", score: expect.any(Number) });
  expect(hit.snippet.length).toBeLessThanOrEqual(160);
  expect(hit.highlights.map(([start, end]) => hit.snippet.slice(start, end))).toEqual(["PHƠI", "SÁNG"]);
});

it("shares a lazy locale load across concurrent requests and keeps locales separate", async () => {
  await expect(runGuideSearch(" ", { locale: "en" })).resolves.toEqual([]);
  expect(fetchIndex).not.toHaveBeenCalled();
  const [first, second, vietnamese] = await Promise.all([
    runGuideSearch("white", { locale: "en" }),
    runGuideSearch("balance", { locale: "en" }),
    runGuideSearch("duong", { locale: "vi" }),
  ]);
  expect(vietnamese.map(({ ref }) => ref)).toEqual(expect.arrayContaining(["guide#nfc", "guide#nfd"]));
  expect(first[0].ref).toBe("guide#english");
  expect(second[0].ref).toBe("guide#english");
  expect(fetchIndex.mock.calls.map(([url]) => url)).toEqual([
    "/guide/en/search-index.json", "/guide/vi/search-index.json",
  ]);
});

it("starts a single module worker on demand and routes out-of-order replies", async () => {
  const { searchGuide } = await import("../../src/lib/guide/search");
  const postMessage = vi.fn();
  const worker = { postMessage, onmessage: null as ((event: { data: unknown }) => void) | null };
  const start = vi.fn(function () { return worker; });
  vi.stubGlobal("Worker", start);
  await expect(searchGuide("  ")).resolves.toEqual([]);
  expect(start).not.toHaveBeenCalled();
  const first = searchGuide("màu");
  const second = searchGuide("color", { locale: "en", limit: 4 });
  expect(start).toHaveBeenCalledTimes(1);
  expect(start).toHaveBeenCalledWith(expect.any(URL), { type: "module" });
  const [[a], [b]] = postMessage.mock.calls;
  expect(b).toMatchObject({ query: "color", options: { locale: "en", limit: 4 } });
  worker.onmessage?.({ data: { id: b.id, hits: [{ ref: "guide#english" }] } });
  worker.onmessage?.({ data: { id: a.id, hits: [{ ref: "guide#nfc" }] } });
  await expect(first).resolves.toEqual([{ ref: "guide#nfc" }]);
  await expect(second).resolves.toEqual([{ ref: "guide#english" }]);
});

it("caps results and retries a failed locale load", async () => {
  const many = Array.from({ length: 25 }, (_, i): [string, string, string] =>
    [`guide#${i}`, "Tiêu đề", "Đường cong"],
  );
  fetchIndex.mockResolvedValueOnce(new Response(null, { status: 503 }));
  fetchIndex.mockResolvedValueOnce(new Response(serialize(many)));
  await expect(runGuideSearch("duong")).rejects.toThrow("503");
  await expect(runGuideSearch("duong", { limit: 30 })).resolves.toHaveLength(20);
  await expect(runGuideSearch("duong", { limit: 2 })).resolves.toHaveLength(2);
  expect(fetchIndex).toHaveBeenCalledTimes(2);
});
