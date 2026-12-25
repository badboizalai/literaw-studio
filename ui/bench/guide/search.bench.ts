// @vitest-environment node
// TC-PERF-GUIDE-002
// Run pnpm guide:build first. Browser transport and main-thread timing are separate.
import { readFileSync } from "node:fs";
import { test } from "vitest";
import { loadGuideSearch } from "../../src/lib/guide/guideSearch.worker";

const json = readFileSync(new URL("../../public/guide/vi/search-index.json", import.meta.url), "utf8");

test("Vietnamese guide search", async ({ bench }) => {
  await bench("load the Vietnamese guide index", () => {
    loadGuideSearch(json, "vi");
  }).run();

  const search = loadGuideSearch(json, "vi");
  const query = "can bang trang";
  let length = 0;
  await bench("search one successive prefix in the loaded Vietnamese guide", () => {
    length = length % query.length + 1;
    search(query.slice(0, length));
  }).run();
});
