import { createRequire } from "node:module";
import { resolve } from "node:path";
import { expect, test as base, type Locator, type Page } from "@playwright/test";
import en from "../../locales/en.json";
import vi from "../../locales/vi.json";
import schema from "../../specs/features/SPEC-U09-settings-gpu-cache-shortcuts/contracts/settings.schema.json";
import { pseudo } from "../../ui/src/lib/i18n/pseudo";
import type { Settings_Serialize } from "../../ui/src/lib/ipc/bindings";

const defaults = Object.fromEntries(Object.entries(schema.properties).map(([key, value]) => [key, value.default]));
const axePath = createRequire(resolve("ui/package.json")).resolve("axe-core/axe.min.js");
const opener = "[data-settings]";
const dialog = (page: Page) => page.getByRole("dialog", { name: /^(Cài đặt|Settings)$/ });
const control = (scope: Locator, key: string) => scope.locator(`[data-help-key="common.settings.${key}"]`);
const shortcut = (scope: Locator, id: string) => scope.locator(`[data-action="${id}"]`);
const saved = (page: Page): Promise<Settings_Serialize> => page.evaluate(() => {
  const { __TAURI_INTERNALS__ } = window as unknown as {
    __TAURI_INTERNALS__: { invoke: (command: string) => Promise<Settings_Serialize> };
  };
  return __TAURI_INTERNALS__.invoke("settings_get");
});

const test = base.extend<{ level: "basic" | "advanced" }>({
  level: ["basic", { option: true }],
  page: async ({ page, level, baseURL }, use) => {
    const external: string[] = [];
    const isExternal = (url: URL) => url.host !== new URL(baseURL!).host;
    await page.route(isExternal, (route) => {
      external.push(route.request().url());
      return route.abort();
    });
    await page.routeWebSocket(isExternal, (socket) => {
      external.push(socket.url());
      return socket.close();
    });
    await page.addInitScript(({ defaults, level }) => {
      const state = structuredClone(defaults) as Settings_Serialize;
      state.ui.level = level;
      const stats = [
        { kind: "thumbs", usedMb: 2356, limitMb: 2048, items: 3000, dir: "C:\\Thumbs" },
        { kind: "ai", usedMb: 600, limitMb: 2048, items: 50, dir: "C:\\AI cache" },
      ];
      const intel = {
        id: "8086:1:0", name: "Intel", vendor: "Intel", vramMb: 2048, integrated: true,
        backends: ["dx12", "vulkan"], tier: "B", driverVersion: "31.0", blockedReason: null, inUse: true,
      };
      const listeners = new Map<number, { event: string; handler: number }>();
      const callbacks = new Map<number, (value: unknown) => void>();
      let nextId = 0;
      function emit(event: string, payload: unknown) {
        for (const [id, listener] of listeners) {
          if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload });
        }
      }
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          transformCallback(callback: (value: unknown) => void) {
            const id = ++nextId;
            callbacks.set(id, callback);
            return id;
          },
          unregisterCallback: (id: number) => callbacks.delete(id),
          async invoke(command: string, args: Record<string, unknown> = {}) {
            switch (command) {
              case "settings_get": return structuredClone(state);
              case "settings_set":
                for (const [key, value] of Object.entries(args.patch as Record<string, unknown>)) {
                  const record = state as unknown as Record<string, unknown>;
                  record[key] = typeof value === "object" && value !== null && key !== "shortcuts"
                    ? { ...record[key] as object, ...value } : value;
                }
                return structuredClone(state);
              case "onboarding_get_state": return { setupVersion: 1 };
              case "app_get_state": return { openSessions: [], runningJobs: [], safeMode: false };
              case "gpu_list_adapters": return [
                intel,
                { ...intel, id: "10de:1:0", name: "NVIDIA", vramMb: 8192, integrated: false, inUse: false,
                  blockedReason: "common.error.E_GPU_UNAVAILABLE" },
                { ...intel, id: "warp", name: "WARP", backends: ["warp"], tier: null, inUse: false },
              ];
              case "gpu_select":
                emit("job://failed", { jobId: "gpu", kind: "gpu.switch", error: {
                  code: "E_GPU_UNAVAILABLE", messageKey: "common.error.E_GPU_UNAVAILABLE",
                } });
                return "gpu";
              case "paths_move":
                if (args.dir !== "cache" || args.dest !== "D:\\Cache Ảnh" || args.mode !== "move") {
                  throw "Unexpected paths_move arguments";
                }
                return "move";
              case "job_cancel":
                if (args.jobId !== "move") throw "Unexpected job_cancel id";
                emit("job://cancelled", { jobId: "move", kind: "paths.move" });
                return null;
              case "ai_models_list": return [];
              case "cache_stats": return structuredClone(stats);
              case "app_clear_cache":
                for (const row of stats) Object.assign(row, { usedMb: 0, items: 0 });
                emit("job://done", { jobId: "clear", kind: "cache.clear", summary: { freedBytes: 4096 } });
                return "clear";
              case "plugin:event|listen": {
                const id = ++nextId;
                listeners.set(id, args as { event: string; handler: number });
                return id;
              }
              case "plugin:event|unlisten": listeners.delete(args.eventId as number); return null;
              default: throw `Settings fixture has no reply for ${command}`;
            }
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      });
    }, { defaults, level });
    await page.goto("/");
    await expect(page.locator(opener)).toBeVisible();
    await use(page);
    expect(external, "External WebView requests").toEqual([]);
  },
});

async function open(page: Page) {
  await page.locator(opener).focus();
  await page.keyboard.press("Control+,");
  const settings = dialog(page);
  await expect(settings.getByRole("navigation").getByRole("button").first()).toBeVisible();
  return settings;
}

function section(settings: Locator, id: keyof typeof vi.common.settings.section) {
  return settings.getByRole("navigation").getByRole("button", {
    name: new RegExp(`^(${vi.common.settings.section[id]}|${en.common.settings.section[id]})$`),
  });
}

// TC-E2E-SET-001
// TC-E2E-019
// TC-PERF-SET-003 (startup chunk only)
test("opens lazily from the keyboard, applies theme and restores focus", async ({ page }, info) => {
  await page.evaluate(() => {
    const observer = new MutationObserver(() => {
      if (performance.getEntriesByName("settings-open-start").length &&
          document.querySelector('[aria-labelledby="settings-title"] nav button') &&
          !performance.getEntriesByName("settings-open").length) {
        performance.measure("settings-open", "settings-open-start");
      }
      if (performance.getEntriesByName("settings-theme-start").length &&
          document.documentElement.dataset.theme === "light") {
        performance.measure("settings-theme", "settings-theme-start");
        observer.disconnect();
      }
    });
    observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true });
    document.addEventListener("keydown", (event) => {
      if (event.ctrlKey && event.code === "Comma") performance.mark("settings-open-start");
    }, { capture: true });
    document.addEventListener("change", (event) => {
      if (event.target instanceof HTMLSelectElement && event.target.dataset.helpKey === "common.settings.theme") {
        performance.mark("settings-theme-start");
      }
    }, { capture: true });
  });
  const resources = () => page.evaluate(() => performance.getEntriesByType("resource").map(({ name }) => name));
  expect(await resources()).not.toEqual(expect.arrayContaining([expect.stringMatching(/\/SettingsPage-[^/]+\.js$/)]));
  const settings = await open(page);
  expect(await resources()).toEqual(expect.arrayContaining([expect.stringMatching(/\/SettingsPage-[^/]+\.js$/)]));
  await expect(settings.getByRole("searchbox")).toBeFocused();
  await control(settings, "theme").selectOption("light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  expect((await saved(page)).theme).toBe("light");
  const timings = await page.evaluate(() => Object.fromEntries(performance.getEntriesByType("measure")
    .filter(({ name }) => name === "settings-open" || name === "settings-theme")
    .map(({ name, duration }) => [name, duration])));
  expect(Object.keys(timings)).toEqual(["settings-open", "settings-theme"]);
  console.log("Chromium mock IPC, input to DOM (ms)", JSON.stringify(timings));
  await info.attach("settings-timings", { body: JSON.stringify(timings), contentType: "application/json" });
  await section(settings, "hints").click();
  await expect(control(settings, "tooltip_mode")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(settings).toBeHidden();
  await expect(page.locator(opener)).toBeFocused();
  await open(page);
  await expect(section(settings, "hints")).toHaveAttribute("aria-current", "page");
});

// TC-E2E-SET-002
// TC-E2E-014
test("settings at 150% font and DPI in English and padded Vietnamese", async ({ page }, info) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1366, height: 768, deviceScaleFactor: 1.5, mobile: false,
  });
  const settings = await open(page);
  await control(settings, "font_scale").selectOption("1.5");
  const language = control(settings, "language_picker");
  for (const locale of ["en", "vi"]) {
    await language.selectOption(locale);
    await expect(page.locator("html")).toHaveAttribute("lang", locale);
    const nav = settings.getByRole("navigation").getByRole("button");
    for (let index = 0; index < await nav.count(); index++) {
      await nav.nth(index).click();
      const body = settings.locator(":scope > section");
      await expect(body.locator(":scope > div").first()).toBeVisible();
      if (locale === "vi") {
        const texts = await body.evaluate((node) => {
          const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
          const values: string[] = [];
          while (walker.nextNode()) values.push(walker.currentNode.textContent ?? "");
          return values;
        });
        await body.evaluate((node, texts) => {
          const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
          for (const text of texts) if (walker.nextNode()) walker.currentNode.textContent = text;
        }, texts.map((text) => /\p{L}/u.test(text) ? pseudo(text) : text));
      }
      expect.soft(await body.evaluate((el) => el.scrollWidth <= el.clientWidth), `${locale} section ${index}`).toBe(true);
      await settings.screenshot({ path: info.outputPath(`${locale}-${index}.png`) });
    }
    await section(settings, "general").click();
  }
});

for (const level of ["basic", "advanced"] as const) {
  test.describe(level, () => {
    test.use({ level });
    // TC-E2E-SET-003 (mock adapter list)
    test("shows adapter metadata, disables the blocked adapter and gates Vulkan", async ({ page }) => {
      const settings = await open(page);
      await section(settings, "performance").click();
      const adapter = control(settings, "gpu.adapter");
      await expect(adapter.locator('option[value="10de:1:0"]')).toBeDisabled();
      await expect(adapter.locator('option[value="warp"]')).toHaveText("WARP");
      await expect(settings.getByText("31.0", { exact: false }).first()).toBeVisible();
      await expect(control(settings, "gpu.backend").locator('option[value="vulkan"]')).toHaveCount(level === "advanced" ? 1 : 0);
      await adapter.selectOption("8086:1:0");
      await control(settings, "gpu.apply").click();
      await page.getByRole("alertdialog").getByRole("button", { name: vi.common.settings.gpu.apply.label }).click();
      await expect(settings.locator('a[href="guide://12-cau-hoi-thuong-gap#faq-loi"]')).toBeVisible();
      await expect(adapter).toHaveValue("auto");
      expect((await saved(page)).gpu.adapter).toBe("auto");
    });
  });
}

// TC-E2E-SET-004
// TC-E2E-019
// TC-E2E-016 (WebView resource traffic only)
test("shows cache usage, rejects invalid limits and refreshes after confirmed clear", async ({ page }) => {
  const settings = await open(page);
  await section(settings, "storage").click();
  await expect(settings.getByText("C:\\Thumbs", { exact: true }).first()).toBeVisible();
  await expect(settings.getByText(vi.common.settings.sidecar.kind, { exact: true })).toBeVisible();
  const limit = control(settings, "cache.thumbs_limit");
  for (const invalid of ["0.5", "60"]) {
    await limit.fill(invalid);
    await limit.press("Tab");
    await expect(limit).toHaveAttribute("aria-invalid", "true");
    expect((await saved(page)).cache.thumbs_max_gb).toBe(2);
  }
  await control(settings, "cache.clear_all").click();
  const confirmation = page.getByRole("alertdialog");
  await confirmation.getByRole("button", { name: vi.common.settings.cache.clear_all.label }).click();
  await expect(settings.getByText(/4\s*(KiB|KB)/i).first()).toBeVisible();
});

// TC-E2E-018 (Unicode argument and cancellation, with IPC mocked)
test("retains the cache location when a Unicode move is cancelled", async ({ page }) => {
  const settings = await open(page);
  await section(settings, "storage").click();
  const dest = "D:\\Cache Ảnh";
  await settings.locator('input[data-help-key="common.settings.paths.cache_dir"]').fill(dest);
  await settings.locator('button[data-help-key="common.settings.paths.cache_dir"]').click();
  const confirmation = page.getByRole("alertdialog");
  await expect(confirmation).toContainText(dest);
  await confirmation.getByRole("button", { name: vi.common.settings.paths.cache_dir.label }).click();
  const cancel = control(settings, "paths.cancel_move");
  await cancel.click();
  await expect(cancel).toBeHidden();
  expect((await saved(page)).paths.cache_dir).toBeNull();
});

// TC-E2E-SET-005
test("updates the effective shortcut sheet, adds Undo and resets the preset", async ({ page }) => {
  const settings = await open(page);
  await section(settings, "shortcuts").click();
  await control(settings, "shortcuts.preset").selectOption("lightroom");
  await expect(shortcut(settings, "shell.module_library").locator("kbd")).toHaveText("G");
  await shortcut(settings, "edit.undo").getByRole("button", { name: vi.common.settings.shortcuts.add_combo }).click();
  await page.keyboard.press("Control+Alt+z");
  await expect(shortcut(settings, "edit.undo").locator("kbd")).toHaveText(["Ctrl+Z", "Ctrl+Alt+Z"]);
  expect((await saved(page)).shortcuts.overrides["edit.undo"]).toContain("Ctrl+Alt+KeyZ");
  await settings.getByRole("button", { name: vi.common.button.close, exact: true }).click();
  await expect(settings).toBeHidden();
  await page.keyboard.press("Control+/");
  const sheet = page.getByRole("dialog", { name: vi.common.shell.shortcuts_sheet.title, exact: true });
  await expect(shortcut(sheet, "shell.module_library").locator("kbd")).toHaveText("KeyG");
  await sheet.getByRole("button", { name: vi.common.button.close }).click();
  await open(page);
  await control(settings, "shortcuts.reset_all").click();
  await page.getByRole("alertdialog").getByRole("button", { name: vi.common.settings.shortcuts.reset_all.label }).click();
  await expect(control(settings, "shortcuts.preset")).toHaveValue("literaw");
  expect((await saved(page)).shortcuts.overrides).toEqual({});
});

// TC-E2E-SET-006 (simulated composition; Telex/VNI need Windows)
test("ignores composition and resolves the Sync conflict only after confirmation", async ({ page }) => {
  const settings = await open(page);
  await section(settings, "shortcuts").click();
  const undo = shortcut(settings, "edit.undo");
  const assign = undo.getByRole("button", { name: vi.common.settings.shortcuts.assign.label, exact: true });
  await assign.click();
  const capture = undo.getByRole("textbox");
  await expect(capture).toBeFocused();
  await capture.dispatchEvent("compositionstart");
  await capture.dispatchEvent("keydown", { key: "â", code: "KeyA", isComposing: true, bubbles: true });
  await capture.dispatchEvent("compositionend", { data: "â" });
  await expect(capture).toBeFocused();
  await page.keyboard.press("Alt+F4");
  await expect(undo.getByRole("alert")).toHaveText(vi.common.settings.shortcuts.reserved);
  expect((await saved(page)).shortcuts.overrides).toEqual({});
  await page.keyboard.press("Escape");
  await expect(settings).toBeVisible();
  for (const choice of [vi.common.button.cancel, vi.common.settings.shortcuts.replace]) {
    await assign.click();
    await page.keyboard.press("Control+Shift+s");
    const conflict = page.getByRole("alertdialog");
    await expect(conflict).toContainText(vi.batch.sync.settings.label);
    await conflict.getByRole("button", { name: choice }).click();
    await expect(conflict).toBeHidden();
    if (choice === vi.common.button.cancel) expect((await saved(page)).shortcuts.overrides).toEqual({});
  }
  await expect(shortcut(settings, "edit.sync").locator("kbd")).toHaveCount(0);
  await expect(undo.locator("kbd")).toHaveText("Ctrl+Shift+S");
});

// TC-E2E-SET-007
// TC-E2E-013
// TC-E2E-021 (axe on Settings; NVDA requires Windows)
test("keyboard section activation and serious/critical axe checks in vi/en, dark/light", async ({ page }) => {
  const settings = await open(page);
  test.setTimeout(45_000);
  await page.addScriptTag({ path: axePath });
  await expect(settings.getByRole("searchbox")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(section(settings, "general")).toBeFocused();
  for (const locale of ["vi", "en"]) {
    for (const theme of ["dark", "light"]) {
      await control(settings, "language_picker").selectOption(locale);
      await control(settings, "theme").selectOption(theme);
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      for (const entry of await settings.getByRole("navigation").getByRole("button").all()) {
        await entry.press("Enter");
        await expect(entry).toHaveAttribute("aria-current", "page");
        await expect(settings.locator(":scope > section > div").first()).toBeVisible();
        const critical = await settings.evaluate(async (element) => {
          const { axe } = window as unknown as {
            axe: { run: (element: Element) => Promise<{ violations: {
              impact?: string;
              id: string;
              nodes: { target: unknown }[];
            }[] }> };
          };
          const { violations } = await axe.run(element);
          return violations.filter(({ impact }) => impact === "serious" || impact === "critical")
            .map(({ id, nodes }) => ({ id, targets: nodes.map(({ target }) => target) }));
        });
        expect.soft(critical, `${locale} ${theme} ${await entry.innerText()}`).toEqual([]);
      }
      await section(settings, "general").press("Enter");
    }
  }
});
