// Component-level coverage for the compare view (T-U02-17, SPEC-U02 AC-U02-15).
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type ImageSummary_Serialize } from "../../src/lib/ipc/bindings";
import { createShortcutRegistry } from "../../src/lib/shell/registry/shortcuts";
import Page from "../../src/routes/library/+page.svelte";

const image = (i: number): ImageSummary_Serialize => ({
  imageId: `i${i}`, filename: `IMG_${i}.ARW`, kind: "raw", w: 6000, h: 4000, rating: 0, flag: null, label: null,
  hasSidecar: false, edited: false, captureTime: null, captureTimeEstimated: false, camera: null, iso: null,
  thumbEtag: null, errorCode: null,
});
const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

beforeEach(() => {
  mockConvertFileSrc("windows");
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(480);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(480);
  HTMLElement.prototype.scrollTo = () => {};
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

async function openAndSelect(count: number) {
  const shortcuts = createShortcutRegistry((k) => k);
  for (const e of Object.values(events)) vi.spyOn(e, "listen").mockResolvedValue(() => {});
  vi.spyOn(commands, "libPickFolder").mockReturnValue(ok({ folderId: "f1", path: "/p" }));
  vi.spyOn(commands, "libScanFolder").mockReturnValue(ok("j1"));
  vi.spyOn(commands, "libListImages").mockReturnValue(ok({ total: 5, items: [0, 1, 2, 3, 4].map(image) }));
  const view = render(Page, { register: (a) => shortcuts.register(a) });
  await fireEvent.click(view.container.querySelector("[data-open-folder]")!);
  await waitFor(() => expect(view.container.querySelector('[role="gridcell"]')).not.toBeNull());
  const key = async (code: string, mods: Partial<KeyboardEventInit> = {}) => {
    const target = view.container.querySelector("[data-compare]") ?? view.container.querySelector('[role="grid"]')!;
    const event = new KeyboardEvent("keydown", { code, bubbles: true, cancelable: true, ...mods });
    target.dispatchEvent(event);
    if (!event.defaultPrevented) shortcuts.dispatch(event, { module: "library", inTextInput: false, composing: false });
    await tick();
  };
  await key("Home");
  for (let i = 1; i < count; i++) await key("ArrowRight", { shiftKey: true });
  const panes = () => [...view.container.querySelectorAll<HTMLElement>("[data-compare] [data-pane]")];
  const images = () => [...view.container.querySelectorAll<HTMLImageElement>("[data-compare] img")];
  return { ...view, key, panes, images };
}

describe("compare", () => {
  // TC-E2E-LIB-005
  it("shows 3 selected images with synced zoom and pan, and flags only the focused one", async () => {
    vi.stubEnv("VITE_LIBRARY_COMPARE", "1");
    const flag = vi.spyOn(commands, "libSetFlag").mockReturnValue(ok({ updated: 1 }));
    const { key, panes, images, container } = await openAndSelect(3);
    await key("KeyC");
    expect(panes()).toHaveLength(3);
    for (const img of images()) {
      vi.spyOn(img, "naturalWidth", "get").mockReturnValue(2560);
      vi.spyOn(img, "naturalHeight", "get").mockReturnValue(1920);
    }
    const transforms = () => images().map((img) => img.style.transform);
    await key("KeyZ"); // 640 px pane, 2560 px preview: 100 % is 4 × fit
    expect(transforms()).toEqual(Array(3).fill("scale(4) translate(0%, 0%)"));
    await key("ArrowRight", { shiftKey: true });
    expect(new Set(transforms()).size).toBe(1);
    expect(transforms()[0]).toBe("scale(4) translate(-2.5%, 0%)");

    await key("ArrowRight");
    expect(panes()[1].getAttribute("aria-pressed")).toBe("true");
    await key("KeyP");
    expect(flag.mock.lastCall).toEqual([["i1"], "pick"]);

    await key("Escape");
    expect(container.querySelector("[data-compare]")).toBeNull();
  });

  it.each([1, 5])("needs 2 to 4 selected images, not %i", async (count) => {
    vi.stubEnv("VITE_LIBRARY_COMPARE", "1");
    const { key, container } = await openAndSelect(count);
    await key("KeyC");
    expect(container.querySelector("[data-compare]")).toBeNull();
  });

  it("does nothing with the flag off", async () => {
    const { key, container } = await openAndSelect(3);
    await key("KeyC");
    expect(container.querySelector("[data-compare]")).toBeNull();
  });
});
