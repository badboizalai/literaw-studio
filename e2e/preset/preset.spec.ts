// TC-E2E-PRESET-001, TC-E2E-PRESET-002 (SPEC-L01 AC-L01-05, -07) on the web build with a stand-in core.
import { expect, test, type Page } from "@playwright/test";
import vi from "../../locales/vi.json";
import { openDevelop } from "../help/develop";

const preset = {
  id: "a",
  hash: "0123456789abcdef",
  source: "user",
  nameText: { vi: "Tone kem" },
  category: "general",
  tags: [],
  context: [],
  avoidContext: [],
  amountDefault: 80,
  groups: ["tone", "color", "wb", "retouch"],
  experimental: false,
  verified: false,
  readonly: false,
  favorite: false,
  order: 0,
};

/** openDevelop's stand-in has no presets: answer the preset commands on top of it. */
async function open(page: Page) {
  await openDevelop(page);
  await page.evaluate((preset) => {
    const internals = (window as unknown as { __TAURI_INTERNALS__: Record<string, unknown> }).__TAURI_INTERNALS__;
    const invoke = internals.invoke as (cmd: string, args: unknown) => Promise<unknown>;
    const applied: unknown[] = [];
    Object.assign(window, { __applied: applied });
    internals.convertFileSrc = (path: string) => `/${path}`;
    internals.invoke = async (cmd: string, args: unknown) => {
      if (cmd === "preset_list") return [preset];
      if (cmd === "preset_preview") return { gen: 1 };
      if (cmd === "preset_preview_end") return null;
      if (cmd === "preset_apply") {
        applied.push(args);
        return { paramsVersion: 1, report: { skipped: [], clamped: [] } };
      }
      return invoke(cmd, args);
    };
  }, preset);
  // The panel listed presets before the stand-in above: searching lists them again.
  await page.getByRole("searchbox", { name: vi.preset.browser.search.label }).fill("Tone");
  await expect(page.getByRole("option", { name: "Tone kem" })).toBeVisible();
}

const applied = (page: Page) => page.evaluate(() => (window as unknown as { __applied: unknown[] }).__applied);

test("TC-E2E-PRESET-001 applies only the ticked groups, by keyboard", async ({ page }) => {
  await open(page);
  const box = (group: "tone" | "color" | "wb" | "retouch") =>
    page.getByRole("checkbox", { name: vi.preset.group[group].label });
  await expect(box("wb")).not.toBeChecked();
  await expect(box("retouch")).not.toBeChecked();
  await box("color").uncheck();
  await page.getByRole("listbox").focus();
  await page.keyboard.press("Shift+ArrowUp");
  await page.keyboard.press("Enter");
  await expect.poll(() => applied(page)).toMatchObject([{ presetId: "a", amount: 85, groups: ["tone"] }]);
});

test("TC-E2E-PRESET-002 warns above 130 % and still applies", async ({ page }) => {
  await open(page);
  const slider = page.getByRole("slider", { name: new RegExp(vi.preset.card.amount.label) });
  const warning = page.getByText(vi.common.warning.preset_strong);
  await slider.fill("130");
  await expect(warning).toBeHidden();
  await slider.fill("131");
  await expect(warning).toBeVisible();
  await page.getByRole("button", { name: vi.preset.card.apply.label }).click();
  await expect.poll(() => applied(page)).toMatchObject([{ amount: 131 }]);
});
