// SPEC-F05 AC-F05-09 and AC-F05-12, on the real Develop panels of the web build.
// shortcut: Chromium, not WebView2, and no exposure slider yet (no Basic panel): use the Detail sliders.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { openDevelop } from "./develop";

const axePath = createRequire(resolve(__dirname, "../../ui/package.json")).resolve("axe-core/axe.min.js");
const tooltip = (page: Page) => page.getByRole("tooltip");
const sliders = (page: Page) => page.locator('[data-panel="edit.detail"] [role="slider"]');

/** Milliseconds from `event` on `target` until the tooltip is in the DOM, timed inside the page. */
async function delayUntilTooltip(target: Locator, event: "pointerenter" | "focusin", trigger: () => Promise<unknown>) {
  await target.evaluate((node, event) => {
    const w = window as unknown as { delay: Promise<number> };
    w.delay = new Promise((done) =>
      node.addEventListener(
        event,
        () => {
          const start = performance.now();
          new MutationObserver((_, observer) => {
            if (!document.getElementById("literaw-help")) return;
            observer.disconnect();
            done(performance.now() - start);
          }).observe(document.body, { childList: true, subtree: true });
        },
        // Capture runs before the help action's listener, which shows a warm tooltip synchronously.
        { once: true, capture: true },
      ),
    );
  }, event);
  await trigger();
  return target.page().evaluate(() => (window as unknown as { delay: Promise<number> }).delay);
}

// TC-E2E-TIP-001
test("tier 1 waits 400 ms, is instant on a neighbour within 600 ms, and follows Tab focus", async ({ page }) => {
  await openDevelop(page);
  const [first, second] = [sliders(page).nth(0), sliders(page).nth(1)];
  await first.scrollIntoViewIfNeeded();

  const cold = await delayUntilTooltip(first, "pointerenter", () => first.hover());
  expect(cold).toBeGreaterThanOrEqual(350);
  expect(cold).toBeLessThanOrEqual(450);

  const warm = await delayUntilTooltip(second, "pointerenter", () => second.hover());
  expect(warm).toBeLessThanOrEqual(16);

  await page.mouse.move(0, 400);
  await expect(tooltip(page)).toHaveCount(0);
  // Start Shift+Tab from a stand-in with no help: on a real control, pressing Shift opens its tooltip and warms the next.
  // Shift+Tab because plain Tab is bound to "toggle panels" in the shell (SPEC-U01).
  await first.evaluate((node) => {
    const stop = document.createElement("span");
    stop.tabIndex = 0;
    node.after(stop);
    stop.focus();
  });
  await page.waitForTimeout(700); // past the warm-up window
  const byTab = await delayUntilTooltip(first, "focusin", () => page.keyboard.press("Shift+Tab"));
  expect(byTab).toBeGreaterThanOrEqual(350);
  expect(byTab).toBeLessThanOrEqual(450);
});

async function expectInsideViewport(page: Page) {
  await expect(tooltip(page)).toBeVisible();
  // floating-ui positions the box one frame after it is inserted.
  await expect
    .poll(() =>
      tooltip(page).evaluate((node) => {
        const box = node.getBoundingClientRect();
        return box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight && box.left + box.top > 0;
      }),
    )
    .toBe(true);
}

async function ariaViolations(page: Page) {
  await page.addScriptTag({ path: axePath });
  return page.evaluate(async () => {
    const { violations } = await (window as unknown as { axe: typeof import("axe-core") }).axe.run(document);
    return violations.filter((v) => v.id.startsWith("aria-")).map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join()}`);
  });
}

// TC-E2E-TIP-002
test.describe("1366x768 at 150% DPI", () => {
  test.use({ viewport: { width: 1366, height: 768 }, deviceScaleFactor: 1.5 });

  test("tooltips at the right edge stay inside the window and pass the aria rules", async ({ page }) => {
    await openDevelop(page);
    for (const control of [sliders(page).first(), page.locator("[data-guide]")]) {
      await control.focus();
      await page.keyboard.press("F1");
      await expectInsideViewport(page);
      expect(await ariaViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(tooltip(page)).toHaveCount(0);
    }
  });

  test("a disabled control says why", async ({ page }) => {
    await openDevelop(page);
    await page.keyboard.press("Control+KeyE");
    await page.locator('[role="dialog"] [data-start]').focus();
    await page.keyboard.press("F1");
    await expectInsideViewport(page);
    await expect(tooltip(page)).toContainText("Tính năng này chưa sẵn sàng.");
  });
});
