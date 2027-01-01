// TC-E2E-SBOM-001 (AC-D07-10): offline Open-source licenses screen via Help menu, keyboard, vi/en.
import { expect, test } from "@playwright/test";

// TC-E2E-SBOM-001
test("opens Open-source licenses offline via Help menu and reads LibRaw LGPL text by keyboard", async ({ page }) => {
  // Block any external network request; only same-origin localhost assets are allowed.
  await page.route("**/*", (route) => {
    const url = route.request().url();
    if (url.startsWith("http://localhost:4173/") || url.startsWith("data:")) return route.continue();
    return route.abort("internetdisconnected");
  });

  await page.goto("/");

  // Open Help menu -> Open-source licenses using keyboard
  const helpMenu = page.locator('[data-menu="help"]');
  await helpMenu.focus();
  await page.keyboard.press("ArrowDown");
  const licensesItem = page.locator('[role="menu"] [role="menuitem"]', { hasText: /Giấy phép mã nguồn mở/i });
  await expect(licensesItem).toBeVisible();
  await licensesItem.focus();
  await page.keyboard.press("Enter");

  const dialog = page.locator('[data-licenses-dialog][role="dialog"]');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator("h2")).toHaveText("Giấy phép mã nguồn mở");

  // Select LibRaw by keyboard
  const librawBtn = dialog.locator("[data-component]", { hasText: "LibRaw" }).first();
  await expect(librawBtn).toBeVisible();
  await librawBtn.focus();
  await page.keyboard.press("Enter");

  await expect(dialog).toContainText("libraw.dll");
  await expect(dialog).toContainText("LGPL-2.1-only");

  // Open full license text by keyboard
  const viewBtn = dialog.locator("[data-view-license]");
  await viewBtn.focus();
  await page.keyboard.press("Enter");

  const licensePre = dialog.locator("pre");
  await expect(licensePre).toContainText("GNU LESSER GENERAL PUBLIC LICENSE");

  // Close with Escape
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});
