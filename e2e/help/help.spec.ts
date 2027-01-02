import { createRequire } from "node:module";
import { resolve } from "node:path";
import { expect, test, type Page } from "@playwright/test";

// axe-core is already a dev dependency of ui; no second copy at the root.
const axePath = createRequire(resolve(__dirname, "../../ui/package.json")).resolve("axe-core/axe.min.js");

const MODULES = ["library", "edit", "retouch", "effects", "export"];
const control = (page: Page) => page.locator('[data-locale="vi"]');
const tooltip = (page: Page) => page.getByRole("tooltip");

/** Keyboard focus, then F1: the long (tier 2) tooltip. */
async function openL2(page: Page) {
  await control(page).focus();
  await page.keyboard.press("F1");
  await expect(tooltip(page).locator("h4").first()).toBeVisible();
}

let errors: string[];
test.beforeEach(async ({ page }) => {
  errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
  await page.waitForLoadState("networkidle"); // long tooltip strings load after startup
});
test.afterEach(() => expect(errors).toEqual([]));

// TC-E2E-HELP-001 (AC-U05-01). Only the default UI level exists so far.
test("every control of every module has a help key with all fields in vi and en", async ({ page }) => {
  for (const module of MODULES) {
    await page.locator(`#tab-${module}`).click();
    const result = await page.evaluate(() => {
      const help = window.__literawHelp!;
      return { ...help.snapshot(), vi: help.missing("vi"), en: help.missing("en") };
    });
    // Not result.route: snapshot() reads the first mounted module, which stays "library" after switching.
    await expect(page.locator(`#module-${module}`)).not.toHaveAttribute("hidden");
    expect(result.keys.length, module).toBeGreaterThan(0);
    expect(result.interactiveWithoutKey, module).toEqual([]);
    expect(result.vi, module).toEqual([]);
    expect(result.en, module).toEqual([]);
  }
});

// TC-E2E-HELP-002 (AC-U05-04)
test.fixme("a locked control shows and announces its reason", () => {
  // No mounted control has a tooltip while disabled: menus suppress tooltips (TT-05) and panels do not exist yet.
});

// TC-E2E-HELP-003 (AC-U05-06)
test.fixme("tooltip media keeps CLS at 0 and respects reduced motion", () => {
  // HelpMedia is not wired into HelpTipBody yet (T-U05-11 open item).
});

// TC-E2E-HELP-004 (AC-U05-11)
test("changing language updates the open tooltip in place within 200 ms", async ({ page }) => {
  await openL2(page);
  const vi = await tooltip(page).locator("h4").allTextContents();
  const viBody = await tooltip(page).innerText();
  await page.keyboard.press("Control+Alt+KeyL");
  await expect(tooltip(page).locator("h4").first()).not.toHaveText(vi[0], { timeout: 200 });
  await expect(tooltip(page).locator("h4")).toHaveCount(vi.length);
  expect(await tooltip(page).innerText()).not.toBe(viBody);
  await expect(control(page)).toBeFocused();
});

// TC-E2E-HELP-005 (AC-U05-12), the part that exists: tier 3 is requested without an error dialog.
test("a second F1 requests the guide anchor without showing an error", async ({ page }) => {
  await page.locator('[data-locale="en"]').click();
  await page.evaluate(() =>
    window.addEventListener("help:open-guide", (e) => (document.title = (e as CustomEvent).detail.anchor)),
  );
  await openL2(page);
  await page.keyboard.press("F1");
  await expect(page).toHaveTitle(/^\d{2}-[a-z0-9-]+#[a-z0-9-]+$/);
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
});

test.fixme("the guide falls back to vi with a not-translated label; removed media leaves no frame", () => {
  // The guide viewer (U06) and tooltip media are not in the app yet.
});

// TC-E2E-HELP-006 (AC-U05-13), automatable part. NVDA speech output stays a manual check.
test("tier 2 is described, keyboard reachable, dismissible, hoverable and passes axe", async ({ page }) => {
  await openL2(page);
  await expect(control(page)).toHaveAttribute("aria-describedby", "literaw-help");
  await tooltip(page).hover();
  await expect(tooltip(page)).toBeVisible();

  await page.addScriptTag({ path: axePath });
  const serious = await page.evaluate(async () => {
    const { violations } = await (window as unknown as { axe: typeof import("axe-core") }).axe.run(document);
    return violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id);
  });
  expect(serious).toEqual([]);

  await page.keyboard.press("Tab");
  await expect(tooltip(page).getByRole("button")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(tooltip(page)).toHaveCount(0);
  await expect(control(page)).toBeFocused();
});
