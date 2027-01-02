// TC-PERF-SBOM-001 (AC-D07-10): <= 500 ms open time with 2,000 components and <= 10 MB heap delta.
import { expect, test } from "@playwright/test";

function makeSyntheticNotices(count: number) {
  const groups = ["library", "dll", "data", "font", "model"] as const;
  const components = Array.from({ length: count }, (_, i) => {
    if (i === 0) {
      return {
        name: "LibRaw",
        version: "0.22.3",
        group: "dll",
        spdx: "LGPL-2.1-only",
        copyright: "Copyright (c) LibRaw LLC",
        text_paths: ["texts/LGPL-2.1-only.txt"],
        note_key: "common.licenses.libraw_note",
      };
    }
    const group = groups[i % 4]; // keep model schema fields clean
    return {
      name: `pkg-${i.toString().padStart(4, "0")}`,
      version: `1.${i % 20}.${i % 10}`,
      group,
      spdx: "MIT",
      copyright: `Copyright (c) Author ${i}`,
    };
  });
  return {
    v: 1,
    app_version: "0.1.0",
    generated: "1970-01-01T00:00:00Z",
    components,
    licenses: {
      MIT: "texts/MIT.txt",
      "LGPL-2.1-only": "texts/LGPL-2.1-only.txt",
    },
  };
}

// TC-PERF-SBOM-001
test("opens 2,000 components within 500 ms and <= 10 MB heap delta", async ({ page }) => {
  const payload = JSON.stringify(makeSyntheticNotices(2000));
  await page.route("**/licenses/notices.json", (route) =>
    route.fulfill({ status: 200, contentType: "application/json", body: payload }),
  );

  await page.goto("/");
  const cdp = await page.context().newCDPSession(page);
  const heap = async () => {
    await cdp.send("HeapProfiler.collectGarbage");
    return (await cdp.send("Runtime.getHeapUsage")).usedSize;
  };

  const before = await heap();
  const elapsed = await page.evaluate(async () => {
    const start = performance.now();
    document.querySelector<HTMLElement>('[data-menu="help"]')?.click();
    await new Promise(requestAnimationFrame);
    const items = [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')];
    const target = items.find((el) => /Giấy phép mã nguồn mở|Open-source licenses/i.test(el.textContent ?? ""));
    target?.click();
    while (document.querySelectorAll("[data-component]").length < 2000) {
      await new Promise(requestAnimationFrame);
    }
    return performance.now() - start;
  });

  const after = await heap();
  expect(elapsed).toBeLessThanOrEqual(500);
  expect(after - before).toBeLessThanOrEqual(10 * 1024 * 1024);
});
