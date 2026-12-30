import { expect } from "@playwright/test";
import { test } from "../../../tools/bench/shell/fixture";
import { pseudo } from "../../src/lib/i18n/pseudo";

const modules = ["library", "edit", "retouch", "effects", "export"];
const regions = ["top", "left", "main", "right", "filmstrip", "status"];

for (const dpi of [1, 1.5, 2]) {
  for (const font of [1, 1.5]) {
    for (const locale of ["vi", "en", "vi-XA"]) {
      // TC-E2E-SHELL-001
      // TC-E2E-014
      test(`layout ${dpi * 100}% DPI, ${font * 100}% font, ${locale}`, async ({ shell }, info) => {
        const cdp = await shell.context().newCDPSession(shell);
        await cdp.send("Emulation.setDeviceMetricsOverride", {
          width: 1366, height: 768, deviceScaleFactor: dpi, mobile: false,
        });
        await shell.locator(`[data-locale="${locale === "en" ? "en" : "vi"}"]`).click();
        await shell.locator("html").evaluate((root, scale) => root.style.setProperty("--font-scale", String(scale)), font);
        const top = shell.locator('[data-region="top"]');
        if (locale === "vi-XA") {
          for (const label of await top.getByRole("tab").all()) {
            await label.evaluate((element, text) => { element.textContent = text; }, pseudo(await label.innerText()));
          }
        }
        for (const module of modules) {
          await shell.locator(`#tab-${module}`).click();
          const overflow = await top.evaluate((header) => {
            const controls = [...header.querySelectorAll<HTMLElement>("button")].filter((el) => el.checkVisibility());
            const bounds = header.getBoundingClientRect();
            return controls.flatMap((el, i) => {
              const box = el.getBoundingClientRect();
              const overlaps = controls.slice(i + 1).some((other) => {
                const b = other.getBoundingClientRect();
                return box.left < b.right && b.left < box.right && box.top < b.bottom && b.top < box.bottom;
              });
              return el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight ||
                box.left < bounds.left || box.right > bounds.right || box.bottom > bounds.bottom || overlaps
                ? [el.textContent?.trim()] : [];
            });
          });
          await shell.screenshot({ path: info.outputPath(`${module}.png`) });
          expect.soft(overflow, module).toEqual([]);
          expect.soft((await shell.locator("main").boundingBox())?.width).toBeGreaterThanOrEqual(480);
        }
      });
    }
  }
}

// TC-E2E-SHELL-001
// TC-E2E-014
test("top bar fits and stays keyboard reachable at 150% font in vi-XA", async ({ shell }) => {
  const cdp = await shell.context().newCDPSession(shell);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1366, height: 768, deviceScaleFactor: 1, mobile: false,
  });
  await shell.locator('[data-locale="vi"]').click();
  await shell.locator("html").evaluate((root) => root.style.setProperty("--font-scale", "1.5"));
  const top = shell.locator('[data-region="top"]');
  for (const label of await top.locator("button:not([data-locale], [data-settings])").all()) {
    await label.evaluate((button, text) => { button.textContent = text; }, pseudo(await label.innerText()));
  }
  await shell.evaluate(() => document.fonts.ready.then(() => undefined));
  const { scrollWidth, clientWidth } = await top.evaluate((header) => ({
    scrollWidth: header.scrollWidth, clientWidth: header.clientWidth,
  }));
  expect(scrollWidth).toBeLessThanOrEqual(clientWidth);

  await shell.keyboard.press("F6");
  await expect(shell.locator('[data-region="left"]')).toBeFocused();
  // Tab toggles the panels. Shift+Tab follows the browser's reverse focus order.
  const tabStops = [
    "[data-guide]", "[data-settings]", '[data-locale="zh-CN"]', '[data-locale="en"]', '[data-locale="vi"]', "#tab-library",
  ];
  for (const selector of tabStops) {
    await shell.keyboard.press("Shift+Tab");
    await expect(top.locator(selector)).toBeFocused();
  }
  for (const module of [...modules.slice(1), modules[0]]) {
    await shell.keyboard.press("ArrowRight");
    await expect(top.locator(`#tab-${module}`)).toBeFocused();
  }
  await shell.keyboard.press("Shift+Tab");
  await expect(top.locator('[data-menu="file"]')).toBeFocused();
  for (const menu of ["edit", "view", "help"]) {
    await shell.keyboard.press("ArrowRight");
    await expect(top.locator(`[data-menu="${menu}"]`)).toBeFocused();
  }

  const controls = top.getByRole("menuitem").or(top.getByRole("tab")).or(top.getByRole("button"));
  await expect(controls).toHaveCount(14);
  for (const control of await controls.all()) {
    await expect(control).toHaveAccessibleName(/\S/);
    await expect(control).toBeInViewport({ ratio: 1 });
  }
});

// TC-E2E-021
// TC-E2E-013
for (const locale of ["vi", "en"]) {
  test(`landmarks, keyboard focus and axe in ${locale}`, async ({ shell }) => {
    await shell.locator(`[data-locale="${locale}"]`).click();
    for (const module of modules) {
      await shell.locator(`#tab-${module}`).click();
      const landmarks = await shell.locator("[data-region]").evaluateAll((elements) =>
        elements.map((element) => [element.getAttribute("data-region"), element.getAttribute("aria-label")]));
      expect(landmarks.map(([region]) => region)).toEqual(regions);
      expect(landmarks.every(([, label]) => !!label && !label.startsWith("common."))).toBe(true);
      await shell.locator("main").hover();
      const violations = await shell.evaluate(async () => {
        const { violations } = await (window as Window & { axe?: typeof import("axe-core") }).axe!.run();
        return violations.filter(({ impact }) => impact === "serious" || impact === "critical")
          .map(({ id, nodes }) => ({ id, targets: nodes.map(({ target }) => target) }));
      });
      expect.soft(violations, module).toEqual([]);
    }
    for (const region of [...regions.slice(1), "top"]) {
      await shell.keyboard.press("F6");
      const landmark = shell.locator(`[data-region="${region}"]`);
      await expect(landmark).toBeFocused();
      await expect(landmark).toHaveCSS("outline-width", "2px");
    }
    await shell.keyboard.press("Shift+F6");
    await expect(shell.locator('[data-region="status"]')).toBeFocused();
  });
}

// TC-E2E-SHELL-002
// TC-PERF-SHELL-001
test("warm module switching retains the panel and meets the 100 ms p95 budget", async ({ shell }, info) => {
  await shell.locator("#tab-edit").click();
  const result = await shell.evaluate(async () => {
    const library = document.querySelector<HTMLElement>("#module-library")!;
    const spacer = document.createElement("div");
    spacer.style.height = "5000px";
    library.append(spacer);
    let unloads = 0;
    window.addEventListener("beforeunload", () => unloads++);
    const times: number[] = [];
    for (let i = 0; i < 40; i++) {
      const tab = document.querySelector<HTMLButtonElement>(i % 2 ? "#tab-edit" : "#tab-library")!;
      const start = performance.now();
      tab.click();
      await new Promise(requestAnimationFrame);
      await new Promise(requestAnimationFrame);
      times.push(performance.now() - start);
      if (i === 0) library.scrollTop = 300;
    }
    document.querySelector<HTMLButtonElement>("#tab-library")!.click();
    await new Promise(requestAnimationFrame);
    return { times, samePanel: library.isConnected, scrollTop: library.scrollTop, unloads };
  });
  await info.attach("switch-ms", { body: JSON.stringify(result), contentType: "application/json" });
  expect(result).toMatchObject({ samePanel: true, scrollTop: 300, unloads: 0 });
  expect(result.times.sort((a, b) => a - b)[37]).toBeLessThanOrEqual(100);
});

// TC-E2E-SHELL-004
// TC-E2E-013
test("shortcut search folds accents and composition does not toggle panels", async ({ shell }) => {
  await shell.keyboard.press("Control+/");
  const sheet = shell.getByRole("dialog");
  const search = sheet.getByRole("searchbox");
  await search.fill("chinh sua");
  await expect(sheet.locator('[data-action="shell.module_edit"]')).toBeVisible();
  const left = shell.locator('[data-region="left"] button[aria-expanded]');
  const expanded = await left.getAttribute("aria-expanded");
  await search.press("Tab");
  await expect(left).toHaveAttribute("aria-expanded", expanded!);
  await search.press("Escape");
  await expect(sheet).toBeHidden();

  await shell.locator("main").focus();
  await shell.locator("main").dispatchEvent("compositionstart");
  await shell.locator("main").dispatchEvent("keydown", { key: "Tab", code: "Tab", isComposing: true });
  await shell.locator("main").dispatchEvent("compositionend", { data: "á" });
  await expect(left).toHaveAttribute("aria-expanded", expanded!);
  await shell.keyboard.press("Tab");
  await expect(left).toHaveAttribute("aria-expanded", expanded === "true" ? "false" : "true");
});

// TC-E2E-016
test("shell navigation and lazy settings work with external requests blocked", async ({ shell }) => {
  for (const module of modules) {
    const tab = shell.locator(`#tab-${module}`);
    await tab.click();
    await expect(tab).toHaveAttribute("aria-selected", "true");
  }
  await shell.locator("[data-settings]").click();
  await expect(shell.getByRole("dialog")).toBeVisible();
  const fontErrors = await shell.evaluate(async () => {
    await document.fonts.ready;
    return [...document.fonts].filter((font) => font.status === "error").map((font) => font.family);
  });
  expect(fontErrors).toEqual([]);
});

// TC-E2E-016
test("first export shortcut opens and restores focus with external requests blocked", async ({ shell }) => {
  const opener = shell.locator("main");
  await opener.focus();
  await shell.keyboard.press("Control+e");
  const dialog = shell.getByRole("dialog");
  await expect(dialog.locator('[id="export.file.format"]')).toBeFocused();
  await shell.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(opener).toBeFocused();
});

// TC-E2E-SHELL-003
test("panel drag persists across webview reload", async ({ shell, native }) => {
  test.skip(!native, "Requires native settings IPC");
  const splitter = shell.locator('[data-region="left"] [role="separator"]');
  const before = Number(await splitter.getAttribute("aria-valuenow"));
  const box = (await splitter.boundingBox())!;
  await shell.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await shell.mouse.down();
  await shell.mouse.move(box.x + box.width / 2 + 45, box.y + box.height / 2);
  await shell.mouse.up();
  await expect(splitter).toHaveAttribute("aria-valuenow", String(before + 45));
  await expect.poll(() => shell.evaluate(async () => {
    type Settings = { ui: { panels: { left_width: number } } };
    const { __TAURI_INTERNALS__ } = window as Window & {
      __TAURI_INTERNALS__?: { invoke: (command: string) => Promise<Settings> };
    };
    return (await __TAURI_INTERNALS__?.invoke("settings_get"))?.ui.panels.left_width;
  })).toBe(before + 45);
  await shell.reload();
  await expect(splitter).toHaveAttribute("aria-valuenow", String(before + 45));
});

// TC-E2E-SHELL-005 — the supported RAW preview and real Explorer drop still need native fixtures.
test("second instance forwards an unsupported Unicode path to the existing window", async ({ shell, native }) => {
  test.skip(!native, "Requires Windows single-instance IPC");
  const { execFile } = await import("node:child_process");
  const { writeFile } = await import("node:fs/promises");
  const { promisify } = await import("node:util");
  const file = test.info().outputPath("Ảnh cưới.docx");
  await writeFile(file, "");
  await shell.locator("#tab-edit").click();
  const start = performance.now();
  await promisify(execFile)(process.env.SHELL_APP!, [file], { timeout: 2000 });
  expect(performance.now() - start).toBeLessThanOrEqual(1000);
  await expect(shell.getByText(/không hỗ trợ/i)).toBeVisible();
  await expect(shell.locator("#tab-edit")).toHaveAttribute("aria-selected", "true");
});

// TC-E2E-SHELL-006
test.fixme("force-kill with two edited images and verify reopen and dismiss", () => {});
// TC-E2E-SHELL-007
test.fixme("reload with a live develop session and retain session ID and edits", () => {});
// TC-E2E-009
test.fixme("change all three modes while preserving develop parameters and preview", () => {});
