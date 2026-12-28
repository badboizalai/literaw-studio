// Component-level coverage for the Library grid (T-U02-12). Playwright and TC-PERF-LIB-003 are not here.
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ImageSummary_Serialize } from "../../src/lib/ipc/bindings";
import { commands, events } from "../../src/lib/ipc/bindings";
import { createShortcutRegistry, type ShortcutAction } from "../../src/lib/shell/registry/shortcuts";
import Grid from "../../src/lib/library/Grid.svelte";
import { emptySelection, select } from "../../src/lib/library/selection";
import Page from "../../src/routes/library/+page.svelte";

const image = (i: number, extra: Partial<ImageSummary_Serialize> = {}): ImageSummary_Serialize => ({
  imageId: `i${i}`,
  filename: `IMG_${i}.ARW`,
  kind: "raw",
  w: 6000,
  h: 4000,
  rating: 0,
  flag: null,
  label: null,
  hasSidecar: false,
  edited: false,
  captureTime: null,
  captureTimeEstimated: false,
  camera: null,
  iso: null,
  thumbEtag: null,
  errorCode: null,
  ...extra,
});

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

beforeEach(() => {
  mockConvertFileSrc("windows");
  // jsdom has no layout: give the scroll container a 4 × 3 cell viewport.
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(480);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(640);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(480);
  HTMLElement.prototype.scrollTo = () => {};
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const cells = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>('[role="gridcell"]')];

describe("selection", () => {
  const idAt = (i: number) => `i${i}`;
  it("handles plain, Ctrl and Shift selection", () => {
    let s = select(emptySelection, 2, {}, idAt);
    s = select(s, 5, { ctrl: true }, idAt);
    expect([...s.ids]).toEqual(["i2", "i5"]);
    s = select(s, 2, { ctrl: true }, idAt);
    expect([...s.ids]).toEqual(["i5"]);
    s = select(s, 4, { shift: true }, idAt);
    expect([...s.ids].sort()).toEqual(["i2", "i3", "i4"]);
  });
});

describe("Grid", () => {
  const props = (total: number) => ({
    total,
    cellSize: 160,
    selection: emptySelection,
    itemAt: (i: number) => image(i),
    onselect: vi.fn(),
  });

  // TC-PERF-LIB-003 (DOM bound only; FPS and RAM need Windows Tier B)
  it("renders only the visible rows of 10,000 images", async () => {
    const { container } = render(Grid, props(10_000));
    await waitFor(() => expect(cells(container).length).toBeGreaterThan(0));
    expect(cells(container).length).toBeLessThan(40);
  });

  // TC-E2E-LIB-001
  it("gives every badge an aria-label and a distinct shape, with no serious axe violations", async () => {
    const items = [
      image(0, { rating: 4, flag: "pick", label: "red", edited: true }),
      image(1, { flag: "reject", label: "green", errorCode: "E_DECODE_CORRUPT" }),
    ];
    const { container } = render(Grid, { ...props(2), itemAt: (i: number) => items[i] });
    await waitFor(() => expect(cells(container)).toHaveLength(2));
    const badges = [...container.querySelectorAll("[data-badge]")];
    expect(badges).toHaveLength(7);
    for (const b of badges) expect(b.getAttribute("aria-label")).toBeTruthy();
    const shape = (name: string) => container.querySelector(`[data-badge="${name}"]`)?.textContent;
    expect(shape("pick")).not.toBe(shape("reject"));
    const severe = (await axe.run(container)).violations.filter((v) => v.impact === "serious" || v.impact === "critical");
    expect(severe).toEqual([]);
  });

  it("reports the viewport at most once per 100 ms", async () => {
    vi.useFakeTimers();
    const onviewport = vi.fn();
    const { container } = render(Grid, { ...props(1000), onviewport });
    await vi.advanceTimersByTimeAsync(200);
    expect(onviewport).toHaveBeenLastCalledWith(0, expect.any(Number));
    onviewport.mockClear();
    const scroller = container.querySelector('[role="grid"]') as HTMLElement;
    for (const top of [1600, 3200, 4800]) {
      scroller.scrollTop = top;
      await fireEvent.scroll(scroller);
    }
    await vi.advanceTimersByTimeAsync(100);
    expect(onviewport.mock.calls.length).toBeLessThanOrEqual(2);
    expect(onviewport.mock.lastCall?.[0]).toBeGreaterThan(0);
  });
});

describe("Library page", () => {
  async function openFolder(count: number) {
    const actions: ShortcutAction[] = [];
    const shortcuts = createShortcutRegistry((k) => k);
    for (const e of Object.values(events)) vi.spyOn(e, "listen").mockResolvedValue(() => {});
    vi.spyOn(commands, "libPickFolder").mockReturnValue(ok({ folderId: "f1", path: "/p" }));
    vi.spyOn(commands, "libScanFolder").mockReturnValue(ok("j1"));
    vi.spyOn(commands, "libListImages").mockImplementation((_f, _filter, _sort, offset, limit) =>
      ok({ total: count, items: Array.from({ length: Math.max(0, Math.min(limit, count - offset)) }, (_, i) => image(offset + i)) }),
    );
    const view = render(Page, {
      register: (a: ShortcutAction) => {
        actions.push(a);
        shortcuts.register(a);
      },
    });
    await fireEvent.click(view.container.querySelector("[data-open-folder]")!);
    await waitFor(() => expect(cells(view.container).length).toBeGreaterThan(0));
    const grid = view.container.querySelector('[role="grid"]') as HTMLElement;
    const key = async (code: string, mods: Partial<KeyboardEventInit> = {}) => {
      const event = new KeyboardEvent("keydown", { code, bubbles: true, cancelable: true, ...mods });
      grid.dispatchEvent(event);
      if (!event.defaultPrevented) shortcuts.dispatch(event, { module: "library", inTextInput: false, composing: false });
      await tick();
    };
    return { ...view, grid, key, actions };
  }

  // TC-E2E-LIB-002
  it("rates, flags and labels 30 selected images", async () => {
    const rating = vi.spyOn(commands, "libSetRating").mockReturnValue(ok({ updated: 30 }));
    const flag = vi.spyOn(commands, "libSetFlag").mockReturnValue(ok({ updated: 30 }));
    const label = vi.spyOn(commands, "libSetLabel").mockReturnValue(ok({ updated: 30 }));
    const { container, key } = await openFolder(30);
    await key("Home");
    await key("End", { shiftKey: true });
    await key("Digit4");
    await key("KeyP");
    await key("Digit7");
    const ids = Array.from({ length: 30 }, (_, i) => `i${i}`);
    expect(rating).toHaveBeenCalledWith(ids, 4);
    expect(flag).toHaveBeenCalledWith(ids, "pick");
    expect(label).toHaveBeenCalledWith(ids, "yellow");
    await waitFor(() => expect(container.querySelector('[data-badge="rating"]')).not.toBeNull());
  });

  // TC-E2E-LIB-007
  it("selects with the keyboard only", async () => {
    const rating = vi.spyOn(commands, "libSetRating").mockReturnValue(ok({ updated: 10 }));
    const { grid, key, container } = await openFolder(100);
    await key("Home");
    for (let i = 0; i < 9; i++) await key("ArrowRight", { shiftKey: true });
    await key("Digit5");
    expect(rating.mock.lastCall?.[0]).toHaveLength(10);

    await key("Home");
    await key("ArrowDown"); // 640 px / 160 px = 4 columns
    expect(grid.getAttribute("aria-activedescendant")).toContain("-4");
    await key("ArrowRight", { ctrlKey: true });
    await key("Space");
    await key("Digit1");
    expect(rating.mock.lastCall?.[0]).toEqual(["i4", "i5"]);
    expect(container.querySelector('[aria-selected="true"]')).not.toBeNull();
  });
});
