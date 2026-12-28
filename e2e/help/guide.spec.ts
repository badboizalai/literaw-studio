// SPEC-U06 (T-U06-12): the guide drawer on the web build, IPC stubbed where a session is needed, network blocked.
// shortcut: Chromium, not WebView2; real History, Ctrl+Z and NVDA wait for the app (verification.md).
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { expect, test, type Page } from "@playwright/test";

const root = resolve(__dirname, "../..");
const json = (path: string) => JSON.parse(readFileSync(resolve(root, path), "utf8"));
const axePath = createRequire(resolve(root, "ui/package.json")).resolve("axe-core/axe.min.js");
const catalog = json("ui/tests/fixtures/param_catalog.raw.json");
const messages = { vi: json("locales/vi.json"), en: json("locales/en.json") };
const recipe = json("docs/05-ux/user-guide/recipes/portrait_soft_bright.json");

type Locale = keyof typeof messages;
type Tree = { [key: string]: string | Tree };
const message = (locale: Locale, key: string) =>
  key.split(".").reduce<Tree | string>((node, part) => (node as Tree)[part], messages[locale]) as string;

/** Every `guide_anchor` of a locale file. */
const anchorsOf = (tree: Tree): string[] =>
  Object.entries(tree).flatMap(([key, value]) =>
    typeof value !== "string" ? anchorsOf(value) : key === "guide_anchor" ? [value] : [],
  );

const SMALL = { width: 1366, height: 768 };
const LARGE = { width: 1920, height: 1080 };

const drawer = (page: Page) => page.locator("[data-guide-drawer]");
const article = (page: Page) => page.locator("#guide-reading > article");
const heading = (page: Page, id: string) => article(page).locator(`[id="${id}"]`);
const searchBox = (page: Page) => drawer(page).getByRole("combobox");
const searchStatus = (page: Page) => drawer(page).locator('[data-guide-search] [aria-live="polite"]');
const rightPanel = (page: Page) => page.locator('aside[data-region="right"]').locator("xpath=..");

async function openGuide(page: Page, ref: string) {
  await page.evaluate(
    (anchor) => window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor } })),
    ref,
  );
}

async function openAt(page: Page, ref: string) {
  await openGuide(page, ref);
  await expect(heading(page, ref.split("#")[1])).toBeFocused();
}

type Call = { command: string; args: Record<string, unknown> };

/** A minimal IPC stand-in (the web build has no Rust core). Settings survive a reload. */
async function mockIpc(page: Page, { level = "advanced", image = true } = {}) {
  await page.addInitScript(
    ({ catalog, level, image }) => {
      const stored = sessionStorage.getItem("e2e-settings");
      const settings = stored
        ? JSON.parse(stored)
        : {
            locale: "vi",
            theme: "dark",
            ui: { font_scale: 1, canvas_bg: "dark", level },
            tooltip: { mode: "on", delay_ms: 400, detail_level: "rich" },
          };
      const calls: { command: string; args: unknown }[] = [];
      const replies: Record<string, (args: { patch?: { ui?: object } }) => unknown> = {
        settings_get: () => settings,
        settings_set: ({ patch }) => {
          const { ui, ...rest } = patch!;
          Object.assign(settings, rest);
          Object.assign(settings.ui, ui);
          sessionStorage.setItem("e2e-settings", JSON.stringify(settings));
          return settings;
        },
        onboarding_get_state: () => ({ setupVersion: 1 }),
        app_get_state: () => ({
          openSessions: image ? [{ sessionId: "e2e", imageId: "e2e", paramsVersion: 0 }] : [],
          runningJobs: [],
          safeMode: false,
        }),
        dev_param_catalog: () => catalog,
        dev_get_params: () => ({ params: {}, paramsVersion: 0, sourceKind: "raw" }),
        dev_wb_info: () => ({ asShot: { tempK: 5500, tint: 0 }, asShotValid: true, auto: null }),
        dev_list_profiles: () => [],
        look_list: () => [],
        dev_set_params: () => 1,
        dev_undo: () => ({}),
        "plugin:event|listen": () => 1,
        "plugin:event|unlisten": () => null,
        "plugin:event|emit": () => null,
      };
      Object.assign(window, {
        __e2eCalls: calls,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          invoke: async (command: string, args: { patch?: { ui?: object } }) => {
            calls.push({ command, args });
            if (!replies[command]) throw `not mocked: ${command}`;
            return structuredClone(replies[command](args));
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      });
    },
    { catalog, level, image },
  );
  await page.goto("/");
}

const calls = (page: Page, command: string) =>
  page.evaluate(
    (name) => (window as unknown as { __e2eCalls: Call[] }).__e2eCalls.filter((c) => c.command === name),
    command,
  );

async function seriousViolations(page: Page) {
  await page.addScriptTag({ path: axePath });
  return page.evaluate(async () => {
    const { violations } = await (window as unknown as { axe: typeof import("axe-core") }).axe.run(document);
    return violations
      .filter((v) => v.impact === "serious" || v.impact === "critical")
      .map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
  });
}

// TC-E2E-016: every test runs offline, and nothing may even try to leave the machine.
let errors: string[];
let external: string[];
test.beforeEach(async ({ page, context }) => {
  errors = [];
  external = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await context.route("**/*", (route) => {
    const url = route.request().url();
    if (new URL(url).hostname === "localhost") return route.fallback();
    external.push(url);
    return route.abort();
  });
});
test.afterEach(() => {
  expect(errors).toEqual([]);
  expect(external).toEqual([]);
});

// TC-E2E-016
test("the guide opens, follows links and searches with no network", async ({ page }) => {
  await page.goto("/");
  await openAt(page, "00-gioi-thieu#ve-app");
  await drawer(page).locator("summary").click();
  await drawer(page).locator('a[href="guide://10-xu-ly-hang-loat-va-xuat-anh#xuat-anh"]').click();
  await expect(heading(page, "xuat-anh")).toBeFocused();
  await searchBox(page).fill("tuong phan");
  await expect(drawer(page).getByRole("option").first()).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
});

// TC-E2E-GUIDE-001 (AC-U06-03)
for (const locale of ["vi", "en"] as const) {
  test(`every guide_anchor of ${locale} opens and focuses its heading`, async ({ page }) => {
    await page.goto("/");
    await page.locator(`[data-locale="${locale}"]`).click();
    const anchors = [...new Set(anchorsOf(messages[locale]))];
    expect(anchors.length).toBeGreaterThan(0);
    for (const ref of anchors) {
      await openGuide(page, ref);
      await expect(heading(page, ref.split("#")[1]), ref).toBeFocused();
      await expect(drawer(page).getByText(message(locale, "common.guide.not_found")), ref).toHaveCount(0);
    }
  });
}

// TC-E2E-004 (AC-U06-15)
test("F1 opens the module article, and a control's own article on the second press", async ({ page }) => {
  await page.goto("/");
  await page.keyboard.press("F1");
  await expect(heading(page, "thu-vien")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(drawer(page)).toHaveCount(0);

  const control = page.locator('[data-locale="vi"]');
  const key = (await control.getAttribute("data-help-key"))!;
  await control.focus();
  await page.keyboard.press("F1");
  await expect(page.getByRole("tooltip").locator("h4").first()).toBeVisible();
  await expect(drawer(page)).toHaveCount(0);
  await page.keyboard.press("F1");
  await expect(heading(page, message("vi", `${key}.guide_anchor`).split("#")[1])).toBeFocused();
});

// TC-E2E-004 (AC-U06-05)
test("the Help button, an unaccented search, English and the contents all work", async ({ page }) => {
  await page.goto("/");
  await page.locator("[data-guide]").click();
  await expect(heading(page, "ve-app")).toBeFocused();
  await searchBox(page).fill("tuong phan");
  await drawer(page).getByRole("option").first().click();
  await expect(article(page)).toContainText(/tương phản/i);

  await page.locator('[data-locale="en"]').click();
  await expect(article(page)).toHaveAttribute("lang", "en");
  await drawer(page).locator("summary").click();
  await drawer(page).locator('a[href="guide://06-retouch-da#lam-min-da"]').click();
  await expect(heading(page, "lam-min-da")).toBeFocused();
});

// TC-E2E-GUIDE-002 (AC-U06-04). Every page is translated, so the English contents are served without page 06.
test("a missing English page shows Vietnamese, and a broken anchor shows the home page", async ({ page }) => {
  await page.route("**/guide/en/toc.json", async (route) => {
    const toc = (await (await route.fetch()).json()) as { pages: { file: string }[] };
    await route.fulfill({ json: { ...toc, pages: toc.pages.filter((p) => p.file !== "06-retouch-da") } });
  });
  await page.goto("/");
  await page.locator('[data-locale="en"]').click();
  await openAt(page, "06-retouch-da#lam-min-da");
  await expect(article(page)).toHaveAttribute("lang", "vi");
  await expect(drawer(page).getByText(message("en", "common.guide.untranslated"))).toBeVisible();

  await openGuide(page, "06-retouch-da#khong-co");
  await expect(heading(page, "ve-app")).toBeFocused();
  await expect(drawer(page).getByText(message("en", "common.guide.not_found"))).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
});

// TC-E2E-GUIDE-003 (AC-U06-06)
test("search is fully keyboard driven and announces the result count", async ({ page }) => {
  await page.goto("/");
  await openAt(page, "00-gioi-thieu#ve-app");
  await page.keyboard.press("/");
  await expect(searchBox(page)).toBeFocused();
  await searchBox(page).pressSequentially("can bang trang");
  const options = drawer(page).getByRole("option");
  await expect(options.first()).toBeVisible();
  await expect(searchStatus(page)).toHaveText(new RegExp(`^${await options.count()} kết quả$`));

  await page.keyboard.press("ArrowDown");
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  if ((await options.count()) > 1) {
    await page.keyboard.press("ArrowDown");
    await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowUp");
  }
  await page.keyboard.press("Enter");
  await expect(options).toHaveCount(0);
  await expect(heading(page, "can-bang-trang")).toBeFocused();

  await page.keyboard.press("Control+f");
  await searchBox(page).pressSequentially("da");
  await expect(options.first()).toBeVisible();
  await page.keyboard.press("Escape"); // the list only
  await expect(options).toHaveCount(0);
  await expect(drawer(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(drawer(page)).toHaveCount(0);
});

/** Pixels scrolled past the heading of `id`, and the height of its section. */
const position = (page: Page, id: string) =>
  article(page).evaluate((node, id) => {
    const headings = [...node.querySelectorAll<HTMLElement>("h1[id], h2[id], h3[id]")];
    const at = headings.findIndex((h) => h.id === id);
    const top = headings[at].getBoundingClientRect().top;
    const end = headings[at + 1]?.getBoundingClientRect().top ?? node.getBoundingClientRect().bottom;
    return { offset: node.parentElement!.getBoundingClientRect().top - top, height: end - top };
  }, id);

// TC-E2E-GUIDE-004 (AC-U06-07)
test("changing language keeps the section, the offset in it, history and the query", async ({ page }) => {
  await page.setViewportSize(SMALL);
  await page.goto("/");
  await openAt(page, "00-gioi-thieu#ve-app");
  await openAt(page, "03-chinh-sua-co-ban#can-bang-trang");
  await article(page).evaluate(
    (node, by) => (node.parentElement!.scrollTop += by),
    (await position(page, "can-bang-trang")).height / 2,
  );
  const before = await position(page, "can-bang-trang");
  const ratio = before.offset / before.height;
  expect(ratio).toBeGreaterThan(0.2);
  await searchBox(page).fill("exposure");

  await page.locator('[data-locale="en"]').click();
  await expect(article(page)).toHaveAttribute("lang", "en");
  // Within one line of the same ratio.
  await expect
    .poll(async () => {
      const after = await position(page, "can-bang-trang");
      return Math.abs(after.offset - ratio * after.height);
    })
    .toBeLessThanOrEqual(24);
  await expect(searchStatus(page)).toHaveText(/^\d+ results?$/);

  await drawer(page).locator('[data-help-key="common.guide.back"]').click();
  await expect(heading(page, "ve-app")).toBeFocused();
});

// TC-E2E-GUIDE-004
test.fixme("changing language keeps the offset in a section with recipe cards", () => {
  // In #tong the cards are appended after the offset is restored, so it should drift by about ratio × card height.
});

// TC-E2E-GUIDE-005 (AC-U06-08)
test("at 1920 px the drawer sits beside a usable panel and remembers its width", async ({ page }) => {
  await page.setViewportSize(LARGE);
  await mockIpc(page);
  await openAt(page, "04-mau-sac-hsl-color-grading#duong-cong");
  await article(page).locator('[data-guide-try="edit.curve.point"][aria-disabled="false"]').click();
  await expect(drawer(page)).toBeVisible();
  await expect(rightPanel(page)).toHaveJSProperty("inert", false);
  // The exposure panel is not in the app yet; any Develop slider shows that the panel stays usable.
  const slider = page.locator('[data-panel="edit.detail"] [role="slider"]').first();
  await slider.focus();
  const value = await slider.getAttribute("aria-valuenow");
  await page.keyboard.press("ArrowRight");
  await expect(slider).not.toHaveAttribute("aria-valuenow", value!);

  const splitter = drawer(page).locator('[data-help-key="view.panel.resize"]');
  const box = (await splitter.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x - 500, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect(splitter).toHaveAttribute("aria-valuenow", "640");
  await expect.poll(async () => (await calls(page, "settings_set")).length).toBeGreaterThan(0);

  await page.reload();
  await openAt(page, "00-gioi-thieu#ve-app");
  await expect(splitter).toHaveAttribute("aria-valuenow", "640");
});

// TC-E2E-GUIDE-005 (AC-U06-08)
test("at 1366×768 the drawer covers the right panel; back, Esc and plain keys stay local", async ({ page }) => {
  await page.setViewportSize(SMALL);
  await page.goto("/");
  const menu = page.locator("[data-guide]");
  await menu.click();
  await expect(heading(page, "ve-app")).toBeFocused();
  await expect(rightPanel(page)).toHaveJSProperty("inert", true);
  expect((await page.locator('main[data-region="main"]').boundingBox())!.width).toBeGreaterThanOrEqual(480);

  await openAt(page, "03-chinh-sua-co-ban#tong");
  await openAt(page, "04-mau-sac-hsl-color-grading#duong-cong");
  await page.keyboard.press("Alt+ArrowLeft");
  await expect(heading(page, "tong")).toBeFocused();

  await page.evaluate(() => {
    const w = window as unknown as { ratingKeys: number };
    w.ratingKeys = 0;
    window.addEventListener("keydown", (e) => e.key === "1" && w.ratingKeys++);
  });
  await page.keyboard.press("1");
  expect(await page.evaluate(() => (window as unknown as { ratingKeys: number }).ratingKeys)).toBe(0);

  await page.keyboard.press("Escape");
  await expect(drawer(page)).toHaveCount(0);
  await expect(menu).toBeFocused();
});

// TC-E2E-GUIDE-006 (AC-U06-09)
for (const viewport of [SMALL, LARGE]) {
  test(`Try focuses and highlights the control at ${viewport.width} px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await mockIpc(page);
    await openAt(page, "04-mau-sac-hsl-color-grading#duong-cong");
    await article(page).locator('[data-guide-try="edit.curve.point"][aria-disabled="false"]').click();
    const target = page.locator('[data-panel] [data-help-key="edit.curve.point"].guide-try-highlight');
    await expect(target).toBeFocused();
    await expect(drawer(page)).toHaveCount(viewport === SMALL ? 0 : 1);
    await expect(page.locator(".guide-try-highlight")).toHaveCount(0, { timeout: 4000 });
  });
}

// TC-E2E-GUIDE-006 (AC-U06-09)
for (const [name, options, reason] of [
  ["basic mode", { level: "basic" }, "common.guide.try_needs_advanced"],
  ["no open image", { image: false }, "common.guide.try_needs_image"],
] as const) {
  test(`Try is disabled with its reason: ${name}`, async ({ page }) => {
    await mockIpc(page, options);
    await openAt(page, "04-mau-sac-hsl-color-grading#duong-cong");
    const button = article(page).locator('[data-guide-try="edit.curve.point"]');
    await expect(button).toHaveAttribute("title", message("vi", reason));
    await expect(button).toHaveAttribute("aria-disabled", "true");
    await button.click({ force: true }); // aria-disabled, so Playwright would wait for it
    await expect(drawer(page)).toBeVisible();
    await expect(page.locator(".guide-try-highlight")).toHaveCount(0);
    expect((await calls(page, "settings_set")).filter((c) => "ui" in (c.args.patch as object))).toEqual([]);
  });
}

// TC-E2E-GUIDE-007 (AC-U06-10)
test("Apply sends the recipe as one history step and its toast undoes it", async ({ page }) => {
  await mockIpc(page);
  await openAt(page, "03-chinh-sua-co-ban#tong");
  const card = article(page).locator(`section[data-guide-recipe="${recipe.id}"]`);
  await expect(card.locator("li")).toHaveCount(4);
  await expect(card).toContainText("+0,30 EV");
  await card.locator('button[aria-disabled="false"]').click();
  await page.locator('[data-toast] [data-help-key="common.menu.edit.undo"]').click();

  await expect.poll(async () => (await calls(page, "dev_undo")).length).toBe(1);
  const applied = await calls(page, "dev_set_params");
  expect(applied).toHaveLength(1);
  expect(applied[0].args).toMatchObject({ patch: recipe.patch, label: recipe.nameKey });
});

// TC-E2E-GUIDE-007 (AC-U06-10)
test.fixme("Ctrl+Z undoes an applied recipe in the real History", () => {
  // AppShell does not register edit.undo yet, and the web build has no History.
});

// TC-E2E-GUIDE-008 (AC-U06-11): the pages with rendered tables. The guide has no images yet.
const tableSections = [
  "00-gioi-thieu#ba-che-do",
  "05-mask-chinh-cuc-bo#cac-loai-mask",
  "08-hieu-ung-anh-sang-film#hieu-ung",
  "09-preset-va-ngu-canh#ngu-canh",
  "11-phim-tat#bang-phim-tat",
  "12-cau-hoi-thuong-gap#faq-loi",
];

for (const locale of ["vi", "en"] as const) {
  test(`table pages pass axe and do not scroll sideways (${locale})`, async ({ page }) => {
    await page.setViewportSize(SMALL);
    await page.goto("/");
    await page.locator(`[data-locale="${locale}"]`).click();
    for (const ref of tableSections) {
      await openAt(page, ref);
      await expect(article(page).locator("table").first(), ref).toBeVisible();
      for (const table of await article(page).locator("table").all()) {
        expect(await table.locator("th").count(), ref).toBeGreaterThan(0);
      }
      expect(await article(page).locator("img:not([alt])").count(), ref).toBe(0);
      // The default drawer is 400 px wide.
      const overflow = await drawer(page)
        .locator("#guide-reading")
        .evaluate((node) => node.scrollWidth - node.clientWidth);
      expect(overflow, ref).toBeLessThanOrEqual(0);
      expect(await seriousViolations(page), ref).toEqual([]);
      // Reopen from empty, so the next page's checks cannot pass on this one.
      await drawer(page).locator('[data-help-key="common.guide.close"]').click();
    }
  });
}

// TC-E2E-021 (AC-U06-11): every module, with the guide open.
for (const locale of ["vi", "en"] as const) {
  test(`every module with the guide open passes axe (${locale})`, async ({ page }) => {
    await page.goto("/");
    await page.locator(`[data-locale="${locale}"]`).click();
    for (const module of ["library", "edit", "retouch", "effects", "export"]) {
      await page.locator(`#tab-${module}`).click();
      await page.locator("[data-guide]").click();
      await expect(article(page).locator("h1, h2, h3").first()).toBeVisible();
      expect(await seriousViolations(page), module).toEqual([]);
      await drawer(page).locator('[data-help-key="common.guide.close"]').click();
    }
  });
}
