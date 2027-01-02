// TC-E2E-FX-002. Set SHELL_APP, then run with the Windows tauri-driver fixture:
// pnpm exec playwright test --config ui/e2e effects/effects.spec.ts --workers 1
import { copyFile, mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import { expect, type Page } from "@playwright/test";
import { test } from "../../../tools/bench/shell/fixture";

async function language(page: Page, locale: string) {
  await page.locator("[data-settings]").click();
  await page.locator('select[data-help-key="common.settings.language_picker"]').selectOption(locale);
  await expect(page.locator("html")).toHaveAttribute("lang", locale);
  await page.keyboard.press("Escape");
}

test.skip(!process.env.SHELL_APP, "Requires the native app to decode and display the image");

test("Effects controls work from a decoded image through keyboard, reset and localized help", async ({ shell }, info) => {
  const folder = info.outputPath("photos");
  await mkdir(folder, { recursive: true });
  await copyFile(resolve("testdata/face/regions_overlay.png"), resolve(folder, "effects.png"));

  // Supply the folder selection without a native picker. The real core scans, opens and renders it.
  const { folderId } = await shell.evaluate(async (path) => {
    const tauri = (window as unknown as { __TAURI_INTERNALS__: {
      invoke: (name: string, args: unknown) => Promise<{ folderId: string }>;
    } }).__TAURI_INTERNALS__;
    return tauri.invoke("lib_open_path", { path });
  }, folder);
  await shell.route(/^https?:\/\/ipc\.localhost\/lib_pick_folder$/, (route) => route.fulfill({
    json: { folderId, path: folder },
    headers: {
      "access-control-allow-origin": new URL(shell.url()).origin,
      "access-control-expose-headers": "Tauri-Response",
      "tauri-response": "ok",
    },
  }));
  await shell.locator("[data-open-folder]").click();
  await shell.getByRole("gridcell").first().dblclick();
  await expect(shell.locator("#module-edit canvas[role=img]")).toBeVisible();
  await shell.locator('[data-level="advanced"]').click();

  const panel = shell.locator('[data-panel="edit.effects"]');
  const grain = panel.locator('[role=slider][data-help-key="effects.grain.amount"]');
  await expect(panel.getByRole("slider")).toHaveCount(13);
  await grain.press("ArrowRight");
  await expect(grain).toHaveAttribute("aria-valuenow", "1");
  await grain.locator("[data-thumb]").dblclick();
  await expect(grain).toHaveAttribute("aria-valuenow", "0");

  const mode = panel.getByRole("combobox");
  await mode.selectOption("orton");
  await expect(mode).toHaveValue("orton");
  await mode.press("Delete");
  await expect(mode).toHaveValue("bloom");

  const violations = await panel.evaluate(async (node) => {
    const axe = (window as unknown as { axe: {
      run(context: Element): Promise<{ violations: { id: string; impact: string }[] }>;
    } }).axe;
    return (await axe.run(node)).violations.filter((rule) => ["serious", "critical"].includes(rule.impact));
  });
  expect(violations).toEqual([]);

  for (const [locale, name, heading] of [
    ["vi", "Hạt phim – Lượng", "Các hiệu ứng"],
    ["en", "Film grain – Amount", "Effects"],
  ]) {
    await language(shell, locale);
    await expect(grain).toHaveAccessibleName(name);
    await grain.press("F1");
    await expect(shell.getByRole("tooltip")).toBeVisible();
    await grain.press("F1");
    await expect(shell.locator("[data-guide-drawer] #hieu-ung")).toHaveText(heading);
    await shell.keyboard.press("Escape");
  }

  // Stress the panel at the shell's minimum sidebar width with labels about 40% longer.
  const spills = await panel.evaluate((node) => {
    const sidebar = node.closest("aside")!;
    sidebar.style.width = "240px";
    for (const element of node.querySelectorAll("h2, button, [data-label], .mode > span, option")) {
      const label = element.firstChild;
      if (label?.nodeType !== Node.TEXT_NODE) continue;
      const value = label.textContent ?? "";
      label.textContent = value + " " + value.slice(0, Math.ceil(value.length * 0.4));
    }
    return node.scrollWidth > node.clientWidth;
  });
  expect(spills).toBe(false);
});
