// SPEC-U03 T-U03-15: Develop a11y, help keys, and layout overflow matrix
// (TC-E2E-003, TC-E2E-014, TC-E2E-021, TC-E2E-DEVUI-007; REQ-U03-28, -29, -32; AC-U03-19, -22).
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { pseudo } from "../../ui/src/lib/i18n/pseudo";
import { openDevelopSession } from "../../tools/bench/slider_latency/developFixture";

const uiRequire = createRequire(resolve(__dirname, "../../ui/package.json"));
const axe = uiRequire("axe-core") as { source: string };

/** Visible text nodes clipped by their own box; slider labels may ellipsise with tooltip (REQ-U03-32). */
const clippedInRightPanel = (page: Page) =>
  page.evaluate(() => {
    const right = document.querySelector<HTMLElement>('aside[data-region="right"]');
    if (!right) return ["missing right panel"];
    return [...right.querySelectorAll<HTMLElement>("*")]
      .filter((node) => {
        if (!node.checkVisibility({ visibilityProperty: true })) return false;
        if (![...node.childNodes].some((c) => c.nodeType === Node.TEXT_NODE && c.textContent!.trim())) return false;
        if (node.clientWidth <= 1 || node.matches(".row > .label")) return false;
        const style = getComputedStyle(node);
        const cuts = (overflow: string) => overflow === "hidden" || overflow === "clip";
        const button = node.tagName === "BUTTON";
        return (
          ((button || cuts(style.overflowX)) && node.scrollWidth > node.clientWidth + 1) ||
          ((button || cuts(style.overflowY)) && node.scrollHeight > node.clientHeight + 1)
        );
      })
      .map((node) => `${node.tagName} ${node.textContent!.trim()}`);
  });

async function padToPseudoLocale(page: Page) {
  const texts = await page.evaluate(() => {
    const right = document.querySelector<HTMLElement>('aside[data-region="right"]');
    if (!right) return [] as string[];
    const out: string[] = [];
    const walker = document.createTreeWalker(right, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const value = walker.currentNode.textContent ?? "";
      if (/\p{L}/u.test(value)) out.push(value);
    }
    return out;
  });
  const padded = texts.map((value) => pseudo(value));
  await page.evaluate((values) => {
    const right = document.querySelector<HTMLElement>('aside[data-region="right"]');
    if (!right) return;
    let i = 0;
    const walker = document.createTreeWalker(right, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const value = walker.currentNode.textContent ?? "";
      if (/\p{L}/u.test(value)) walker.currentNode.textContent = values[i++];
    }
  }, padded);
}

// TC-E2E-003, TC-E2E-021 (AC-U03-19, REQ-U03-28, REQ-U03-29)
test("TC-E2E-003 TC-E2E-021 Develop panels pass axe-core, ARIA sliders, and ToolKey coverage in vi and en", async ({
  page,
}) => {
  await openDevelopSession(page);
  await page.addScriptTag({ content: axe.source });

  for (const lang of ["vi", "en"] as const) {
    if (lang === "en") {
      await page.getByRole("button", { name: /English/i }).click();
      await expect(page.locator("html")).toHaveAttribute("lang", "en");
    }

    const report = await page.evaluate(async () => {
      const right = document.querySelector<HTMLElement>('aside[data-region="right"]')!;
      const results = await (window as unknown as { axe: { run: (el: HTMLElement) => Promise<{ violations: Array<{ id: string; impact?: string }> }> } }).axe.run(right);
      const serious = results.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
      const sliders = [...right.querySelectorAll<HTMLElement>('[role="slider"]')];
      const badSliders = sliders
        .filter((s) => !s.hasAttribute("aria-valuemin") || !s.hasAttribute("aria-valuemax") || !s.hasAttribute("aria-valuenow"))
        .map((s) => s.getAttribute("data-help-key") ?? s.outerHTML.slice(0, 60));
      const registry = window.__literawHelp!;
      const keys = [...registry.mounted().keys()];
      const covered = keys.flatMap(registry.elements);
      const interactive = [...right.querySelectorAll<HTMLElement>("button, select, input, [role='slider'], [role='switch']")];
      const missingHelp = interactive
        .filter((el) => el.checkVisibility({ visibilityProperty: true }) && !covered.some((host) => host.contains(el)) && !el.closest("[data-help-key]"))
        .map((el) => el.getAttribute("aria-label") ?? el.textContent?.trim() ?? el.tagName);
      return { serious, sliderCount: sliders.length, badSliders, missingHelp, missingTranslations: registry.missing(document.documentElement.lang) };
    });

    expect(report.sliderCount).toBeGreaterThan(10);
    expect(report.serious).toEqual([]);
    expect(report.badSliders).toEqual([]);
    expect.soft(report.missingHelp).toEqual([]);
    expect.soft(report.missingTranslations).toEqual([]);
  }
});

// TC-E2E-DEVUI-007, TC-E2E-014 (AC-U03-22, REQ-U03-32)
test("TC-E2E-DEVUI-007 TC-E2E-014 layout matrix 1366x768 x fontScale 100/150% x vi/en/vi-XA has 0 overflow", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await openDevelopSession(page);

  const cdp = await page.context().newCDPSession(page);
  for (const deviceScaleFactor of [1, 1.5, 2]) {
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1366, height: 768, deviceScaleFactor, mobile: false,
    });
    expect(await page.evaluate(() => devicePixelRatio)).toBe(deviceScaleFactor);
    for (const fontScale of [1, 1.5]) {
      await page.evaluate((scale) => {
        document.documentElement.style.setProperty("--font-scale", String(scale));
      }, fontScale);

      expect.soft(await clippedInRightPanel(page), `vi at DPI ${deviceScaleFactor}, font ${fontScale}`).toEqual([]);

      await page.getByRole("button", { name: /English/i }).click();
      await expect(page.locator("html")).toHaveAttribute("lang", "en");
      expect.soft(await clippedInRightPanel(page), `en at DPI ${deviceScaleFactor}, font ${fontScale}`).toEqual([]);

      await page.getByRole("button", { name: /Tiếng Việt/i }).click();
      await expect(page.locator("html")).toHaveAttribute("lang", "vi");
      await padToPseudoLocale(page);
      expect.soft(await clippedInRightPanel(page), `vi-XA at DPI ${deviceScaleFactor}, font ${fontScale}`).toEqual([]);

      // Re-render the original strings before the next factor.
      await page.getByRole("button", { name: /English/i }).click();
      await page.getByRole("button", { name: /Tiếng Việt/i }).click();
      await expect(page.locator("html")).toHaveAttribute("lang", "vi");
    }
  }
});
