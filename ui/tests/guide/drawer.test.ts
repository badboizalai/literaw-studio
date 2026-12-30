import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { flushSync } from "svelte";
import { settings, setSettings } from "../../src/lib/settings/store.svelte";
import type { Settings_Serialize } from "../../src/lib/ipc/bindings";
import { setLocale } from "../../src/lib/i18n";
import en from "../../../locales/en.json";
import vietnamese from "../../../locales/vi.json";

vi.mock("../../src/lib/settings/store.svelte", async (importOriginal) => ({
  ...await importOriginal<typeof import("../../src/lib/settings/store.svelte")>(),
  setSettings: vi.fn(async (patch) => { settings.value = patch; }),
}));

const heading = "ve-app";
const home = "00-gioi-thieu";
const library = "02-thu-vien-va-chon-anh";
const moduleHeading = "thu-vien";
const press = (target: Node | Window, key: string, altKey = false) => fireEvent.keyDown(target, { key, altKey });
const open = (anchor: string) => window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor } }));

beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    if (url.endsWith("toc.json")) return Response.json({
      buildHash: "test",
      pages: [{ file: home, title: "Intro", sections: [], fallbackFrom: url.includes("/en/") ? "vi" : undefined },
        { file: library, title: "Library", sections: [] }],
    });
    return new Response(url.includes(home) ? `<h2 id="${heading}">Giới thiệu</h2>` :
      `<h2 id="${moduleHeading}">Thư viện</h2><a href="guide://${home}#${heading}">Home</a>`);
  }));
});
afterEach(async () => {
  cleanup();
  settings.value = null;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await setLocale("vi");
});

// TC-UNIT-GUIDE-003
it("opens the module via F1 and lets a control claim both tooltip F1 presses", async () => {
  const { container } = render(AppShell);
  await press(document.body, "F1");
  await vi.dynamicImportSettled();
  await waitFor(() => expect(document.activeElement?.id).toBe(moduleHeading));
  await press(document.activeElement!, "Escape");
  const button = container.querySelector<HTMLButtonElement>("[data-guide]")!;
  button.focus();
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "F1" }));
  await Promise.resolve();
  expect(document.querySelector('[role="tooltip"]')).not.toBeNull();
  expect(document.querySelector("[data-guide-drawer]")).toBeNull();
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await press(button, "F1");
  expect(document.querySelector('[role="tooltip"]')).not.toBeNull();
  expect(document.querySelector(`#${moduleHeading}`)).toBeNull();
  await press(button, "F1");
  await waitFor(() => expect(document.activeElement?.id).toBe(heading));
});

// TC-UNIT-GUIDE-005
it("traverses article links and restores focus after Esc without leaking single keys", async () => {
  const { container, getByText } = render(AppShell);
  const opener = container.querySelector<HTMLButtonElement>("[data-guide]")!;
  opener.focus();
  open(`${library}#${moduleHeading}`);
  await waitFor(() => expect(document.activeElement?.id).toBe(moduleHeading));
  await fireEvent.click(getByText("Home"));
  await waitFor(() => expect(document.activeElement?.id).toBe(heading));
  await press(document.activeElement!, "ArrowLeft", true);
  await waitFor(() => expect(document.activeElement?.id).toBe(moduleHeading));
  const key = vi.fn();
  window.addEventListener("keydown", key);
  try {
    await press(document.activeElement!, "1");
    expect(key).not.toHaveBeenCalled();
  } finally {
    window.removeEventListener("keydown", key);
  }
  await press(document.activeElement!, "Escape");
  expect(document.activeElement).toBe(opener);
});

// TC-UNIT-GUIDE-010
it("localizes drawer chrome and identifies Vietnamese fallback content in English", async () => {
  await setLocale("en");
  const { findByText, getByRole } = render(AppShell);
  open(`${home}#${heading}`);
  const article = await findByText("Giới thiệu");
  expect(article.closest("[lang]")?.getAttribute("lang")).toBe("vi");
  expect(await findByText("Not translated yet")).toBeTruthy();
  expect(getByRole("complementary", { name: en.common.guide.title })).toBeTruthy();
  expect(vietnamese.common.guide.title).toBe("Sổ hướng dẫn");
});

// TC-UNIT-GUIDE-005
it("clamps saved and resized widths and overlays below 480 px of remaining space", async () => {
  let measure: () => void = () => {};
  let viewport = 1720;
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly callback: () => void) {}
    observe(target: Element) {
      if (target.classList.contains("shell")) measure = this.callback;
    }
    disconnect() {}
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => viewport);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.dataset.region === "left" ? 280 : 320;
  });
  settings.value = { ui: { guide_width: 700 } } as unknown as Settings_Serialize;
  const { container, getByRole } = render(AppShell);
  open(`${home}#${heading}`);
  const drawer = await waitFor(() => getByRole("complementary", { name: vietnamese.common.guide.title }));
  const splitter = drawer.querySelector('[role="separator"]')!;
  const panel = container.querySelector('[data-region="right"]')!.parentElement!;
  expect(splitter.getAttribute("aria-valuenow")).toBe("640");
  expect(panel.inert).toBe(false);
  viewport--;
  flushSync(measure);
  expect(panel.inert).toBe(true);
  await press(splitter, "ArrowRight");
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ui: { guide_width: 624 } }));
  expect(panel.inert).toBe(false);
});
