// Library part of TC-E2E-013 and TC-E2E-018 on the web build with a stand-in core.
// shortcut: develop sliders, export and real NTFS paths need the native app with a decoder (T-P11-15).
import { expect, test } from "@playwright/test";
import { calls, openApp, tabTo } from "../../../tools/bench/library_soak/core";

// TC-E2E-013
test("TC-E2E-013 opens, selects and rates with the keyboard only", async ({ page }) => {
  await openApp(page, [{ path: "/photos", count: 30 }]);
  await tabTo(page, "[data-open-folder]");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("gridcell").first()).toBeVisible();
  await tabTo(page, '[role="grid"]');
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("5");
  await expect.poll(async () => (await calls(page)).at(-1)).toMatchObject({
    cmd: "lib_set_rating",
    args: { imageIds: ["f0i0", "f0i1"], rating: 5 },
  });
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-loupe]")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("grid")).toBeFocused();
});

// TC-E2E-018
test("TC-E2E-018 lists and opens a folder with a Vietnamese path", async ({ page }) => {
  const names = ["IMG 001.RAF", "Ảnh cưới — Chị Hạnh & Anh Minh.RAF", "Ảnh (NFD).RAF".normalize("NFD")];
  await openApp(page, [{ path: "D:\\Ảnh cưới\\Chị Hạnh & Anh Minh", names, count: names.length }]);
  await tabTo(page, "[data-open-folder]");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("gridcell")).toHaveCount(3);
  for (const [i, name] of names.entries()) {
    await expect(page.getByRole("gridcell").nth(i).locator("img")).toHaveAttribute("alt", name);
  }
  await tabTo(page, '[role="grid"]');
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-loupe] img[data-preview]")).toHaveAttribute("alt", names[2]);
});
