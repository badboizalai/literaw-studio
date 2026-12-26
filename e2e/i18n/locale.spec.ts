// SPEC-F05 AC-F05-01, -15, -16 (I18N-T07, I18N-T08), on the real Develop panels of the web build.
// shortcut: Chromium on the CI runner, not WebView2 on a Tier B PC; screenshots are attached, not compared with baselines.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { pseudo } from "../../ui/src/lib/i18n/pseudo";
import { openDevelop } from "../help/develop";

type Tree = { [key: string]: string | Tree };
const messages = (id: string) => {
  const flat = new Map<string, string>();
  const walk = (tree: Tree, prefix: string) => {
    for (const [key, value] of Object.entries(tree)) {
      if (typeof value === "string") flat.set(prefix + key, value);
      else walk(value, `${prefix}${key}.`);
    }
  };
  walk(JSON.parse(readFileSync(resolve(__dirname, `../../locales/${id}.json`), "utf8")), "");
  return flat;
};

/** Every text node and string attribute exposed to the user. */
const texts = (page: Page) =>
  page.evaluate(() => {
    const found: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      if (!walker.currentNode.parentElement?.closest("script, style")) found.push(walker.currentNode.textContent!.trim());
    }
    for (const attribute of ["aria-label", "aria-valuetext", "title", "placeholder", "alt"]) {
      for (const node of document.body.querySelectorAll(`[${attribute}]`)) found.push(node.getAttribute(attribute)!.trim());
    }
    return found.filter((text) => /\p{L}/u.test(text));
  });

/** Switches between vi and en with the shortcut; resolves once the DOM has been unchanged for 50 ms. */
const switchLocale = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<number>((done) => {
        const start = performance.now();
        let last = start;
        const finish = () => {
          observer.disconnect();
          done(last - start);
        };
        let timer = window.setTimeout(finish, 1000); // nothing changed at all
        const observer = new MutationObserver(() => {
          last = performance.now();
          clearTimeout(timer);
          timer = window.setTimeout(finish, 50);
        });
        observer.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true });
        window.dispatchEvent(new KeyboardEvent("keydown", { key: "l", code: "KeyL", ctrlKey: true, altKey: true }));
      }),
  );

async function openL2(page: Page) {
  await page.locator('[data-panel="edit.detail"] [role="slider"]').first().focus();
  await page.keyboard.press("F1");
  await expect(page.getByRole("tooltip").locator("h4").first()).toBeVisible();
}

// TC-E2E-I18N-001
test("English replaces every Vietnamese string without a reload", async ({ page }) => {
  await openDevelop(page);
  await openL2(page);
  await page.evaluate(() => window.addEventListener("beforeunload", () => sessionStorage.setItem("unloaded", "1")));
  const en = messages("en");
  const english = new Set(en.values());
  const viOnly = new Set([...messages("vi")].filter(([key, value]) => en.get(key) !== value && !english.has(value)).map(([, v]) => v));
  const before = await texts(page);
  expect(before.filter((text) => viOnly.has(text)).length).toBeGreaterThan(20);

  await switchLocale(page);

  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(page.getByRole("tooltip")).toBeVisible();
  const vietnamese = /[ăâđêôơưàảãáạằẳẵắặầẩẫấậèẻẽéẹềểễếệìỉĩíịòỏõóọồổỗốộờởỡớợùủũúụừửữứựỳỷỹýỵ]/i;
  // Language names are written in their own language.
  const left = (await texts(page)).filter((text) => viOnly.has(text) || (vietnamese.test(text) && !text.includes("Tiếng Việt")));
  expect(left).toEqual([]);
  expect(await page.evaluate(() => sessionStorage.getItem("unloaded"))).toBeNull();
});

// TC-PERF-I18N-001
test("switching the locale settles within 200 ms at p95", async ({ page }) => {
  await openDevelop(page);
  await openL2(page);
  const times: number[] = [];
  for (let i = 0; i < 20; i++) times.push(await switchLocale(page));
  times.sort((a, b) => a - b);
  expect(times[0]).toBeGreaterThan(0); // the DOM really changed every time
  expect(times[18]).toBeLessThanOrEqual(200);
});

/** Text cut off by its own box: hidden overflow or an ellipsis. Scroll containers are fine. */
const clipped = (page: Page) =>
  page.evaluate(() =>
    [...document.body.querySelectorAll<HTMLElement>("*")]
      .filter((node) => {
        if (!node.checkVisibility({ visibilityProperty: true })) return false;
        if (![...node.childNodes].some((child) => child.nodeType === Node.TEXT_NODE && child.textContent!.trim())) return false;
        // Inline boxes have no size of their own; 1 px boxes are screen-reader-only text.
        // Slider labels may ellipsise (AC-F05-16).
        if (node.clientWidth <= 1 || node.matches(".row > .label")) return false;
        const style = getComputedStyle(node);
        const cuts = (overflow: string) => overflow === "hidden" || overflow === "clip";
        const button = node.tagName === "BUTTON";
        return (
          ((button || cuts(style.overflowX)) && node.scrollWidth > node.clientWidth + 1) ||
          ((button || cuts(style.overflowY)) && node.scrollHeight > node.clientHeight + 1)
        );
      })
      .map((node) => `${node.tagName} ${node.textContent!.trim()}`),
  );

/** vi-XA is not a runtime locale: pads the rendered Vietnamese text in place. */
const padText = async (page: Page) => {
  const nodes = await page.evaluate(() => {
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const found: string[] = [];
    while (walker.nextNode()) found.push(walker.currentNode.textContent!);
    return found;
  });
  await page.evaluate(
    (padded) => {
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let i = 0; walker.nextNode(); i++) walker.currentNode.textContent = padded[i];
    },
    nodes.map((text) => (/\p{L}/u.test(text) && !text.startsWith("[") ? pseudo(text) : text)),
  );
};

// TC-E2E-I18N-002
for (const locale of ["vi", "en", "vi-XA", "zh-CN"]) {
  test(`${locale}: no clipped text on the main screen`, async ({ page }, info) => {
    await openDevelop(page);
    if (locale !== "vi-XA") {
      await page.locator(`[data-locale="${locale}"]`).click();
      await expect(page.locator("html")).toHaveAttribute("lang", locale);
    }
    for (const module of ["library", "edit", "retouch", "effects", "export"]) {
      await page.locator(`#tab-${module}`).click();
      await page.mouse.move(0, 400);
      if (locale === "vi-XA") await padText(page);
      await page.evaluate(() => document.fonts.ready.then(() => undefined));
      await info.attach(`${locale}-${module}`, { body: await page.screenshot(), contentType: "image/png" });
      expect.soft(await clipped(page), module).toEqual([]);
    }
  });
}
