import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import HelpMedia from "../../src/lib/help/HelpMedia.svelte";
import viJson from "../../../locales/vi.json";

const key = "edit.basic.highlights";
const media = {
  file: `assets/help/${key}.webp`,
  posterFile: `assets/help/${key}.poster.webp`,
  width: 240 as const,
  height: 150 as const,
  bytes: 60_000,
  animated: true,
  frames: 30,
  durationMs: 2000,
  loopCount: 2 as const,
};
const show = (entries: Record<string, typeof media> = { [key]: media }) =>
  render(HelpMedia, { toolKey: key, entries }).container;
const reduceMotion = () => vi.stubGlobal("matchMedia", () => ({ matches: true }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

// TC-UNIT-HELP-006
describe("TC-UNIT-HELP-006 help media", () => {
  it("renders nothing for a key without media", () => {
    expect(show({}).querySelector("img, div")).toBeNull();
  });

  it("reserves 240×150 and plays the animation lazily, with alt text and no button", () => {
    const el = show();
    const img = el.querySelector("img")!;
    expect(img.getAttribute("src")).toBe(media.file);
    expect(img.getAttribute("width")).toBe("240");
    expect(img.getAttribute("height")).toBe("150");
    expect(img.getAttribute("loading")).toBe("lazy");
    expect(img.getAttribute("decoding")).toBe("async");
    expect(img.alt).toBe(viJson.common.tooltip.example_alt.replace("{label}", viJson.edit.basic.highlights.label));
    expect(el.querySelector("button")).toBeNull();
  });

  it("shows the poster under reduced motion until the play button is pressed", async () => {
    reduceMotion();
    const el = show();
    const img = el.querySelector("img")!;
    const button = el.querySelector("button")!;
    expect(img.getAttribute("src")).toBe(media.posterFile);
    expect(button.getAttribute("aria-label")).toBe(viJson.common.tooltip.example_play);
    await fireEvent.click(button);
    expect(img.getAttribute("src")).toBe(media.file);
    expect(button.getAttribute("aria-label")).toBe(viJson.common.tooltip.example_pause);
    await fireEvent.click(button);
    expect(img.getAttribute("src")).toBe(media.posterFile);
  });

  it("removes the frame on a load error and warns once per key", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    for (let i = 0; i < 2; i++) {
      const el = show();
      await fireEvent.error(el.querySelector("img")!);
      expect(el.querySelector("img, div")).toBeNull();
    }
    expect(warn).toHaveBeenCalledTimes(1);
  });
});
