// Info panel and loupe (T-U02-14). TC-E2E-LIB-004 and TC-PERF-LIB-005 are covered here at component
// level only: jsdom has no protocol images, decoder or timing.
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, events, type ImageMetaView_Serialize, type ImageSummary_Serialize } from "../../src/lib/ipc/bindings";
import { formatMeta } from "../../src/lib/library/formatMeta";
import InfoPanel from "../../src/lib/library/InfoPanel.svelte";
import { createShortcutRegistry, type ShortcutAction } from "../../src/lib/shell/registry/shortcuts";
import Page from "../../src/routes/library/+page.svelte";

const meta: ImageMetaView_Serialize = {
  filename: "IMG_1.ARW", sizeBytes: 25 * 1024 * 1024 + 512 * 1024, make: "Sony", model: "ILCE-7M4",
  lensMake: "Sony", lensModel: "FE 24-70mm F2.8 GM II", minFocalMm: 24, maxFocalMm: 70, iso: 800,
  shutterNum: 1, shutterDen: 250, fNumber: 2.8, focalMm: 50, focal35mm: 50, biasEv: -0.7, metering: "matrix",
  flashFired: false, wbMode: "auto", capturedAt: "2026-03-05T17:08:09", tzOffset: "+07:00", width: 7008,
  height: 4672, orientation: 1, artist: "A", copyright: "C", iptcCaption: "Cap", iptcKeywords: ["a", "b"],
  iptcLocation: "Hue", rating: 4, label: "red", fujiDr: null, fujiFilmSim: null,
  gps: { lat: 16.463713, lon: 107.590866, altM: 12 }, bodySerial: "BODY123", lensSerial: "LENS456",
};

const value = (rows: ReturnType<typeof formatMeta>, id: string) => rows.find((row) => row.id === id)?.value;

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

beforeEach(() => {
  mockConvertFileSrc("windows");
  vi.spyOn(commands, "libGetMetadata").mockImplementation((_, include) =>
    ok(include ? meta : { ...meta, gps: null, bodySerial: null, lensSerial: null }));
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("TC-UNIT-LIB-008 formatMeta", () => {
  // TC-UNIT-LIB-008
  it("formats by locale", () => {
    const vi_ = formatMeta(meta, "vi-VN");
    expect(value(vi_, "captured_at")).toBe("05/03/2026 17:08 +07:00");
    expect(value(vi_, "aperture")).toBe("f/2,8");
    expect(value(vi_, "file_size")).toBe("25,5 MB");
    expect(value(vi_, "gps")).toBe("16,463713, 107,590866, 12 m");
    const en = formatMeta(meta, "en-US");
    expect(value(en, "captured_at")).toBe("03/05/2026 17:08 +07:00");
    expect(value(en, "shutter")).toBe("1/250 s");
    expect(value(en, "bias")).toBe("-0.7 EV");
    expect(value(en, "focal_range")).toBe("24–70 mm");
    expect(value(en, "dimensions")).toBe("7008 × 4672");
    expect(en.filter((row) => row.value !== undefined || row.key).length).toBeGreaterThanOrEqual(20);
  });

  // TC-UNIT-LIB-008
  it("has no location or serial rows without them", () => {
    const rows = formatMeta({ ...meta, gps: null, bodySerial: null, lensSerial: null }, "vi-VN");
    expect(rows.map((row) => row.id).filter((id) => /gps|serial/.test(id))).toEqual([]);
  });
});

describe("InfoPanel", () => {
  // TC-UNIT-LIB-008
  it("keeps GPS and serials out of the DOM until asked", async () => {
    const view = render(InfoPanel, { imageId: "i1" });
    await waitFor(() => expect(view.container.textContent).toContain("ILCE-7M4"));
    expect(commands.libGetMetadata).toHaveBeenLastCalledWith("i1", false);
    expect(view.container.innerHTML).not.toMatch(/16[.,]463713|BODY123|LENS456/);
    expect(view.container.querySelectorAll("dt").length).toBeGreaterThanOrEqual(20);

    await fireEvent.click(view.getByRole("button"));
    await waitFor(() => expect(view.container.textContent).toContain("BODY123"));
    expect(commands.libGetMetadata).toHaveBeenLastCalledWith("i1", true);
    expect((await axe.run(view.container, { rules: { region: { enabled: false } } })).violations).toEqual([]);
  });
});

const image = (i: number): ImageSummary_Serialize => ({
  imageId: `i${i}`, filename: `IMG_${i}.ARW`, kind: "raw", w: 6000, h: 4000, rating: 0, flag: null, label: null,
  hasSidecar: false, edited: false, captureTime: null, captureTimeEstimated: false, camera: null, iso: null,
  thumbEtag: null, errorCode: null,
});

async function library() {
  HTMLElement.prototype.scrollTo = () => {};
  for (const [name, size] of [["offsetWidth", 640], ["offsetHeight", 480], ["clientWidth", 640], ["clientHeight", 480]] as const) {
    vi.spyOn(HTMLElement.prototype, name, "get").mockReturnValue(size);
  }
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  for (const event of [events.libScanProgress, events.libChanged, events.libThumbReady]) {
    vi.spyOn(event, "listen").mockResolvedValue(() => {});
  }
  vi.spyOn(commands, "libPickFolder").mockReturnValue(ok({ folderId: "f", path: "/p" }));
  vi.spyOn(commands, "libScanFolder").mockReturnValue(ok("job"));
  vi.spyOn(commands, "libListImages").mockReturnValue(ok({ items: [0, 1, 2, 3, 4].map(image), total: 5 }));
  vi.spyOn(commands, "libPrefetch").mockReturnValue(ok(null));
  const rate = vi.spyOn(commands, "libSetRating").mockReturnValue(ok({ updated: 1 }));
  const registry = createShortcutRegistry((key) => key);
  const onopenimage = vi.fn();
  const view = render(Page, { register: (action: ShortcutAction) => registry.register(action), onopenimage });
  await fireEvent.click(view.container.querySelector("[data-open-folder]")!);
  await waitFor(() => expect(view.container.querySelectorAll('[role="gridcell"]')).toHaveLength(5));
  const press = (code: string) => {
    const target = (document.activeElement ?? document.body) as HTMLElement;
    const event = new KeyboardEvent("keydown", { code, key: code, bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    if (!event.defaultPrevented) registry.dispatch(event, { module: "library", inTextInput: false, composing: false });
    return Promise.resolve();
  };
  return { view, press, rate, onopenimage };
}

describe("loupe (TC-E2E-LIB-004, component level)", () => {
  it("opens with E, follows the arrows, prefetches 2 ahead and 1 behind, and Escape returns", async () => {
    const { view, press, rate } = await library();
    const grid = view.getByRole("grid");
    grid.focus();
    await press("ArrowRight");
    await press("KeyE");
    const loupe = await waitFor(() => view.container.querySelector<HTMLElement>("[data-loupe]")!);
    const shown = () => loupe.querySelector<HTMLImageElement>("img[data-preview]")!.getAttribute("src");
    expect(shown()).toContain("/i1/2560");
    expect(loupe.querySelector("img[data-placeholder]")!.getAttribute("src")).toContain("/i1/1024");
    expect(commands.libPrefetch).toHaveBeenLastCalledWith(["i2", "i3", "i0"]);

    await press("ArrowRight");
    await waitFor(() => expect(shown()).toContain("/i2/2560"));
    expect(commands.libPrefetch).toHaveBeenLastCalledWith(["i3", "i4", "i1"]);
    expect(loupe.querySelector('[aria-current="true"] img')!.getAttribute("src")).toContain("/i2/256");

    await press("Digit5");
    await waitFor(() => expect(rate).toHaveBeenCalledWith(["i2"], 5));

    expect((await axe.run(view.container, { rules: { region: { enabled: false } } })).violations).toEqual([]);

    await press("Escape");
    await waitFor(() => expect(view.container.querySelector("[data-loupe]")).toBeNull());
  });

  it("opens Develop on Enter and double click in the grid", async () => {
    const { view, press, onopenimage } = await library();
    const grid = view.getByRole("grid");
    grid.focus();
    await press("ArrowRight");
    await press("Enter");
    expect(onopenimage).toHaveBeenLastCalledWith("i1");

    const cell = view.container.querySelectorAll('[role="gridcell"]')[3];
    await fireEvent.click(cell);
    await fireEvent.dblClick(cell);
    expect(onopenimage).toHaveBeenLastCalledWith("i3");
    expect(view.container.querySelector("[data-loupe]")).toBeNull();
  });
});
