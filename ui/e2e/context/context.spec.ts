// TC-E2E-CTX-001, TC-E2E-CTX-002 (SPEC-L04 T-L04-06). The web build has no Rust core: IPC is a stand-in.
import { expect, test, type Page } from "@playwright/test";
import { createRequire } from "node:module";
import vi from "../../../locales/vi.json" with { type: "json" };
import { openDevelop } from "../../../e2e/help/develop";

const AXE = createRequire(new URL("../../package.json", import.meta.url)).resolve("axe-core/axe.min.js");

const preset = (id: string, extra: object = {}) => ({
  id, hash: "0123456789abcdef", source: "user", nameText: { vi: `Tên ${id}` }, context: [], avoidContext: [],
  groups: ["tone"], amountDefault: 100, favorite: false, experimental: false, ...extra,
});
// L01 order; `rec` is recommended, `fit` matches the context, `avoid` must be flagged.
const PRESETS = [
  preset("plain"),
  preset("avoid", { context: ["graduation"], avoidContext: ["graduation"] }),
  preset("fit", { context: ["graduation"], experimental: true }),
  preset("rec"),
  preset("tail"),
];

type Sent = { command: string; args: Record<string, unknown> }[];

async function open(page: Page, { recommended = ["rec"], presets = PRESETS } = {}) {
  // Registered before openDevelop's own init script, so the panel sees these replies from its first call.
  await page.addInitScript(
    ({ recommended, presets }) => {
      type Internals = {
        invoke: (command: string, args: Record<string, unknown>) => Promise<unknown>;
        convertFileSrc?: (path: string) => string;
      };
      const sent: Sent = [];
      let context: string | null = null;
      let internals: Internals;
      const wrap = (inner: Internals) => {
        const invoke = inner.invoke;
        inner.convertFileSrc = (path) => `/${path}`;
        inner.invoke = async (command, args) => {
          if (command.startsWith("ctx_") || command === "preset_apply") sent.push({ command, args });
          switch (command) {
            case "ctx_list":
              return [{
                id: "graduation", nameKey: "context.profile.graduation.label",
                goalKey: "common.context.goal.graduation", avoidKeys: ["common.context.avoid.graduation_1"],
                level: 1, icon: "cap", recommendedPresetIds: recommended,
              }];
            case "ctx_get":
              return context;
            case "ctx_set_for_images":
              context = args.contextId as string | null;
              return (args.imageIds as string[]).map((imageId) => ({ imageId, error: null }));
            case "ctx_apply":
              return 1;
            case "preset_list":
              return presets;
            case "preset_apply":
              return { paramsVersion: 1, report: { skipped: [], clamped: [] } };
            default:
              return invoke(command, args);
          }
        };
        return inner;
      };
      Object.assign(window, { sent });
      Object.defineProperty(window, "__TAURI_INTERNALS__", {
        configurable: true,
        get: () => internals,
        set: (value: Internals) => (internals = wrap(value)),
      });
    },
    { recommended, presets },
  );
  await openDevelop(page);
}

const sent = (page: Page) => page.evaluate(() => (window as unknown as { sent: Sent }).sent);
const select = (page: Page) => page.getByRole("combobox", { name: vi.context.profile.select.label });
const names = (page: Page) => page.locator('[role="option"] [data-name]').allTextContents();
const applyContext = (page: Page) => page.getByRole("button", { name: vi.context.apply.button.label });

async function axeViolations(page: Page) {
  await page.addScriptTag({ path: AXE });
  return page.evaluate(async () => {
    const axe = (window as unknown as { axe: { run(q: string, o: object): Promise<{ violations: { id: string }[] }> } }).axe;
    const result = await axe.run(".presets", { rules: { "color-contrast": { enabled: true } } });
    return result.violations.map((v) => v.id);
  });
}

test("TC-E2E-CTX-001 selecting orders and badges presets; applying an avoided preset explains why", async ({ page }) => {
  await open(page);
  await expect(page.locator('[role="option"]')).toHaveCount(5);
  expect(await names(page)).toEqual(PRESETS.map((p) => `Tên ${p.id}`));

  await select(page).selectOption("graduation");
  await expect(page.getByText(vi.common.context.goal.graduation)).toBeVisible();
  // recommended, then matching in L01 order, then the rest in L01 order; stable on every reload.
  const ordered = ["rec", "avoid", "fit", "plain", "tail"].map((id) => `Tên ${id}`);
  await expect.poll(() => names(page)).toEqual(ordered);
  const search = page.getByRole("searchbox", { name: vi.preset.browser.search.label });
  await search.fill("y");
  await search.fill("");
  await expect.poll(() => names(page)).toEqual(ordered);
  expect((await sent(page)).find((c) => c.command === "ctx_set_for_images")?.args)
    .toEqual({ imageIds: ["e2e"], contextId: "graduation" });
  expect((await sent(page)).some((c) => c.command === "ctx_apply")).toBe(false);

  const option = (id: string) => page.locator('[role="option"]', { hasText: `Tên ${id}` });
  const badges = vi.common.preset.badge;
  await expect(option("avoid")).toContainText(badges.context_avoid);
  await expect(option("avoid")).not.toContainText(badges.context_fit);
  await expect(option("fit")).toContainText(badges.context_fit);
  await expect(option("fit")).toContainText(badges.experimental);
  await expect(option("rec")).toContainText(badges.context_fit);
  await expect(option("plain")).not.toContainText(badges.context_fit);

  await option("avoid").dblclick();
  const message = vi.common.preset.context_avoid_message
    .replace("{context}", vi.context.profile.graduation.label)
    .replace("{reason}", vi.common.preset.context_avoid_reason);
  await expect(page.getByText(message)).toBeVisible();
  expect(await axeViolations(page)).toEqual([]);
});

test("TC-E2E-CTX-002 opt-ins start off, keyboard and focus work, +40 % text is not clipped", async ({ page }) => {
  await open(page);
  await select(page).selectOption("graduation");

  await applyContext(page).focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: vi.context.apply.button.label });
  const withPreset = dialog.getByRole("checkbox", { name: vi.context.apply.with_preset.label });
  const withRetouch = dialog.getByRole("checkbox", { name: vi.context.apply.with_retouch.label });
  await expect(withPreset).not.toBeChecked();
  await expect(withRetouch).not.toBeChecked();
  expect(await axeViolations(page)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(applyContext(page)).toBeFocused();
  expect((await sent(page)).some((c) => c.command === "ctx_apply")).toBe(false);

  await page.keyboard.press("Enter");
  await withPreset.focus();
  await page.keyboard.press("Space");
  await dialog.getByRole("button", { name: vi.common.button.ok }).press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(applyContext(page)).toBeFocused();
  expect((await sent(page)).find((c) => c.command === "ctx_apply")?.args)
    .toEqual({ sessionId: "e2e", opts: { withPreset: true, withRetouch: false } });

  // vi-XA is not in production builds: pad the rendered text by 40 % and look for clipped boxes.
  await applyContext(page).click();
  const clipped = await page.evaluate(() => {
    const roots = [...document.querySelectorAll(".presets, dialog[open]")];
    for (const root of roots) {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const text = node.textContent?.trim();
        if (text) node.textContent += ` ${"ố".repeat(Math.ceil(text.length * 0.4))}`;
      }
    }
    return roots
      .flatMap((root) => [...root.querySelectorAll("button, label, p, li, h3, dialog, .context")])
      .filter((el) => el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0)
      .map((el) => `${el.tagName} ${el.textContent?.slice(0, 40)}`);
  });
  expect(clipped).toEqual([]);
});

test("TC-E2E-CTX-002 without a pack the preset opt-in is disabled", async ({ page }) => {
  await open(page, { recommended: [], presets: [] });
  await select(page).selectOption("graduation");
  await applyContext(page).click();
  await expect(page.getByRole("checkbox", { name: vi.context.apply.with_preset.label })).toBeDisabled();
});
