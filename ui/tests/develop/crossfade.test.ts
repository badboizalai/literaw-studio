import { cleanup, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../locales/vi.json";
import EmbeddedCrossfade from "../../src/lib/develop/canvas/EmbeddedCrossfade.svelte";
import { setLocale } from "../../src/lib/i18n";

const SRC = "data:image/jpeg;base64,AAAA";

function setReducedMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (q: string) => ({ matches: reduce && q.includes("reduce") }));
}

function mount(props: { embedded?: string | null; ready?: boolean; width?: number; height?: number }) {
  return render(EmbeddedCrossfade, {
    props: { embedded: SRC, ready: false, width: 300, height: 200, ...props },
  });
}

// TC-E2E-PYR-001 (mức component: jsdom không có trình duyệt thật, E2E thật vẫn cần chạy riêng)
describe("EmbeddedCrossfade", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    setReducedMotion(false);
    await setLocale("vi");
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("keeps the embedded image and shows the aria-live loading label until the first final frame", async () => {
    const { container, getByText } = mount({ ready: false });
    await tick();
    const img = container.querySelector("img");
    expect(img?.getAttribute("src")).toBe(SRC);
    const label = getByText(viJson.view.status.loading_raw.label);
    expect(label.closest("[aria-live]")?.getAttribute("aria-live")).toBe("polite");
  });

  it("crossfades over 150 ms once ready, then removes the embedded image", async () => {
    const { container, rerender } = mount({ ready: false });
    await rerender({ ready: true });
    await tick();
    const img = container.querySelector("img");
    expect(img).not.toBeNull();
    expect(img?.classList.contains("fading")).toBe(true);

    vi.advanceTimersByTime(149);
    expect(container.querySelector("img")).not.toBeNull();
    vi.advanceTimersByTime(1);
    await tick();
    expect(container.querySelector("img")).toBeNull();
  });

  it("switches instantly when prefers-reduced-motion is set", async () => {
    setReducedMotion(true);
    const { container, rerender } = mount({ ready: false });
    await rerender({ ready: true });
    await tick();
    expect(container.querySelector("img")).toBeNull();
  });

  it("keeps the wrapper at the given CSS size so the layers stay aligned", async () => {
    const { container } = mount({ ready: false, width: 640, height: 480 });
    await tick();
    const wrap = container.querySelector<HTMLElement>(".embedded-crossfade");
    expect(wrap?.style.width).toBe("640px");
    expect(wrap?.style.height).toBe("480px");
  });

  it("hides the loading label once ready", async () => {
    const { queryByText, rerender } = mount({ ready: false });
    await rerender({ ready: true });
    await tick();
    expect(queryByText(viJson.view.status.loading_raw.label)).toBeNull();
  });
});
