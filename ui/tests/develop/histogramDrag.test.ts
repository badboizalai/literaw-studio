// TC-UNIT-DEVUI-012: drag the five histogram regions (AC-U03-12, REQ-U03-16).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import Histogram from "../../src/lib/develop/histogram/Histogram.svelte";
import { setLocale, tTool } from "../../src/lib/i18n";
import rawJson from "../fixtures/param_catalog.raw.json";

const PATHS = ["/tone/blacks", "/tone/shadows", "/exposure/ev", "/tone/highlights", "/tone/whites"];
const catalog = (rawJson as unknown as FactoryMeta[]).filter((m) => PATHS.includes(m.path));
const source = { start: async () => {}, stop: () => {} };
// The graph is 256 px wide in these tests; the five regions are 51.2 px each.
const X = {
  blacks: 26,
  shadows: 77,
  exposure: 128,
  highlights: 179,
  whites: 230,
};

describe("Histogram regions", () => {
  let values: Record<string, unknown>;
  let committer: {
    begin: ReturnType<typeof vi.fn>;
    push: ReturnType<typeof vi.fn>;
    end: ReturnType<typeof vi.fn>;
  };

  beforeEach(async () => {
    await setLocale("vi");
    values = {};
    committer = {
      begin: vi.fn(() => "/tone/shadows#1"),
      push: vi.fn(),
      end: vi.fn(async () => {}),
    };
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 256,
      height: 100,
      right: 256,
      bottom: 100,
      x: 0,
      y: 0,
      toJSON() {},
    } as DOMRect);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  const mount = () =>
    render(Histogram, {
      props: {
        sessionId: "s1",
        source,
        onToggleClipping: () => {},
        catalog,
        store: { get: (p: string) => values[p] },
        committer: committer as never,
      },
    });

  it("hover fills the region under the pointer and names its parameter", async () => {
    const { getByRole, queryByRole, container } = mount();
    const graph = getByRole("img");
    const names: [keyof typeof X, string][] = [
      ["blacks", "edit.basic.blacks"],
      ["shadows", "edit.basic.shadows"],
      ["exposure", "edit.basic.exposure"],
      ["highlights", "edit.basic.highlights"],
      ["whites", "edit.basic.whites"],
    ];
    for (const [region, key] of names) {
      await fireEvent.pointerMove(graph, { clientX: X[region] });
      const tip = queryByRole("tooltip");
      expect(tip?.textContent).toBe(tTool(key as never, "label"));
      expect(container.querySelectorAll(".region.hover")).toHaveLength(1);
    }
    await fireEvent.pointerLeave(graph);
    expect(queryByRole("tooltip")).toBeNull();
  });

  it("drag +40 px in the shadows region moves tone/shadows like its slider and ends as one step", async () => {
    const { getByRole } = mount();
    const graph = getByRole("img");
    await fireEvent.pointerDown(graph, {
      clientX: X.shadows,
      button: 0,
      pointerId: 1,
    });
    expect(committer.begin).toHaveBeenCalledWith("/tone/shadows");
    await fireEvent.pointerMove(graph, { clientX: X.shadows + 40 });
    // 0 → 40/256 of the range −100…100, snapped to step 1
    expect(committer.push).toHaveBeenLastCalledWith("/tone/shadows", 31, "/tone/shadows#1");
    await fireEvent.pointerUp(graph, { pointerId: 1 });
    expect(committer.end).toHaveBeenCalledWith("/tone/shadows#1");
  });
});
