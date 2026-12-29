// TC-E2E-PRESET-003 (AC-L01-14, REQ-L01-23, REQ-L01-27):
// Preset browser keyboard navigation, ARIA roles/names, Amount slider 5 % step,
// and user preset name verbatim across vi/en locales.
// Note: NVDA live speech verification runs on Windows host (see verification.md).
import { expect, test } from "@playwright/test";
import en from "../../locales/en.json";
import vi from "../../locales/vi.json";
import { openDevelop } from "../help/develop";

test("TC-E2E-PRESET-003 preset names and Amount are accessible by keyboard in vi and en", async ({ page }) => {
  await openDevelop(page);
  await page.evaluate(() => {
    const internals = (window as unknown as {
      __TAURI_INTERNALS__: {
        invoke: (cmd: string, args: unknown) => Promise<unknown>;
        convertFileSrc: (path: string) => string;
      };
    }).__TAURI_INTERNALS__;
    const invoke = internals.invoke;
    const applied: unknown[] = [];
    Object.assign(window, { presetApplications: applied });
    internals.convertFileSrc = (path) => `/${path}`;
    internals.invoke = async (cmd, args) => {
      if (cmd === "preset_list") {
        return [
          {
            id: "wedding_0",
            hash: "0123456789abcdef",
            source: "user",
            nameText: { vi: "Cưới mộc" },
            category: "general",
            tags: [],
            context: [],
            avoidContext: [],
            amountDefault: 80,
            groups: ["tone"],
            experimental: false,
            verified: false,
            readonly: false,
            favorite: false,
            order: 0,
          },
          {
            id: "wedding_1",
            hash: "abcdef0123456789",
            source: "pack",
            packId: "pack_demo",
            nameText: { vi: "Cưới sáng" },
            category: "general",
            tags: [],
            context: [],
            avoidContext: [],
            amountDefault: 80,
            groups: ["tone"],
            experimental: false,
            verified: false,
            readonly: false,
            favorite: false,
            order: 1,
          },
        ];
      }
      if (cmd === "preset_amount_state") return { active: false };
      if (cmd === "preset_apply") {
        applied.push(args);
        return { paramsVersion: 1, report: { skipped: [], clamped: [] } };
      }
      return invoke(cmd, args);
    };
  });

  const search = page.locator('[data-help-key="preset.browser.search"]');
  await search.fill("Cưới");

  for (const [locale, strings] of [
    ["vi", vi],
    ["en", en],
  ] as const) {
    if (locale === "en") {
      await page.getByRole("button", { name: /English/i }).click();
      await expect(page.locator("html")).toHaveAttribute("lang", "en");
    }

    const list = page.getByRole("listbox", { name: strings.common.menu.preset });
    const first = list.getByRole("option", { name: "Cưới mộc", exact: true });
    const second = list.getByRole("option", { name: "Cưới sáng", exact: true });
    await expect(first).toBeVisible();
    await expect(second).toBeVisible();

    await list.focus();
    await expect(list).toBeFocused();
    await page.keyboard.press("Home");
    await expect(first).toHaveAttribute("aria-selected", "true");
    await expect(list).toHaveAttribute("aria-activedescendant", (await first.getAttribute("id"))!);
    await expect(page.getByRole("heading", { name: "Cưới mộc", exact: true })).toBeVisible();

    await page.keyboard.press("ArrowDown");
    await expect(second).toHaveAttribute("aria-selected", "true");
    await expect(list).toHaveAttribute("aria-activedescendant", (await second.getAttribute("id"))!);
    await expect(page.getByRole("heading", { name: "Cưới sáng", exact: true })).toBeVisible();
    // Unverified pack status is communicated as text, not colour alone (spec §6 A11y).
    await expect(page.getByText(strings.common.preset.pack_unverified)).toBeVisible();

    const slider = page.getByRole("slider", { name: new RegExp(strings.preset.card.amount.label) });
    await slider.focus();
    await expect(slider).toBeFocused();
    await expect(slider).toHaveAttribute("aria-valuetext", "80%");
    await page.keyboard.press("Shift+ArrowRight");
    await expect(slider).toHaveAttribute("aria-valuetext", "85%");

    await list.focus();
    await page.keyboard.press("Enter");
    await expect
      .poll(() =>
        page.evaluate(() => (window as unknown as { presetApplications: unknown[] }).presetApplications),
      )
      .toMatchObject(
        Array.from({ length: locale === "vi" ? 1 : 2 }, () => ({
          presetId: "wedding_1",
          amount: 85,
          groups: ["tone"],
        })),
      );
  }
});
