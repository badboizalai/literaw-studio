// TC-UNIT-LIB-007 (UI part): FilterBar controls, per-folder session memory, sort and a11y (REQ-U02-15, REQ-U02-29).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LibFilter_Deserialize, LibSort } from "../../src/lib/ipc/bindings";
import FilterBar, { clearSessionFilters } from "../../src/lib/library/FilterBar.svelte";

beforeEach(() => {
  clearSessionFilters();
});

afterEach(() => {
  cleanup();
  clearSessionFilters();
});

describe("FilterBar (REQ-U02-15)", () => {
  it("builds LibFilter from multi-filter combinations and clears without resetting sort", async () => {
    const changes: Array<{ filter: LibFilter_Deserialize; sort: LibSort }> = [];
    const { container } = render(FilterBar, {
      folderId: "f1",
      cameras: ["Sony ILCE-7M4", "FUJIFILM X-T5"],
      onchange: (filter, sort) => changes.push({ filter, sort }),
    });

    const ratingSel = container.querySelector("[data-filter-rating]") as HTMLSelectElement;
    const ratingMode = container.querySelector("[data-filter-rating-mode]") as HTMLSelectElement;
    const flagSel = container.querySelector("[data-filter-flag]") as HTMLSelectElement;
    const editedSel = container.querySelector("[data-filter-edited]") as HTMLSelectElement;
    const cameraSel = container.querySelector("[data-filter-camera]") as HTMLSelectElement;
    const isoMin = container.querySelector("[data-filter-iso-min]") as HTMLInputElement;
    const isoMax = container.querySelector("[data-filter-iso-max]") as HTMLInputElement;
    const redBtn = container.querySelector("[data-filter-label='red']") as HTMLButtonElement;
    const greenBtn = container.querySelector("[data-filter-label='green']") as HTMLButtonElement;
    const rawBtn = container.querySelector("[data-filter-kind='raw']") as HTMLButtonElement;
    const sortBySel = container.querySelector("[data-sort-by]") as HTMLSelectElement;
    const sortDirBtn = container.querySelector("[data-sort-dir]") as HTMLButtonElement;
    const clearBtn = container.querySelector("[data-filter-clear]") as HTMLButtonElement;

    expect(clearBtn.disabled).toBe(true);

    // Rating >= 3
    await fireEvent.change(ratingSel, { target: { value: "3" } });
    expect(changes.at(-1)?.filter).toEqual({ minRating: 3 });

    // Switch to exact rating = 3
    await fireEvent.change(ratingMode, { target: { value: "exact" } });
    expect(changes.at(-1)?.filter).toEqual({ exactRating: 3 });

    // Flag = none (maps to `flag: null` -> Rust `Some(None)`)
    await fireEvent.change(flagSel, { target: { value: "none" } });
    expect(changes.at(-1)?.filter.flag).toBeNull();
    expect("flag" in (changes.at(-1)?.filter ?? {})).toBe(true);

    // Flag = pick
    await fireEvent.change(flagSel, { target: { value: "pick" } });
    expect(changes.at(-1)?.filter.flag).toBe("pick");

    // Multi-select labels
    await fireEvent.click(redBtn);
    await fireEvent.click(greenBtn);
    expect(changes.at(-1)?.filter.labels).toEqual(["red", "green"]);

    // Edited = yes, file type = raw, ISO 400..3200, camera = Sony ILCE-7M4
    await fireEvent.change(editedSel, { target: { value: "yes" } });
    await fireEvent.click(rawBtn);
    await fireEvent.input(isoMin, { target: { value: "400" } });
    await fireEvent.input(isoMax, { target: { value: "3200" } });
    await fireEvent.change(cameraSel, { target: { value: "Sony ILCE-7M4" } });

    expect(changes.at(-1)?.filter).toEqual({
      exactRating: 3,
      flag: "pick",
      labels: ["red", "green"],
      edited: true,
      kinds: ["raw"],
      isoMin: 400,
      isoMax: 3200,
      camera: "Sony ILCE-7M4",
    });
    expect(clearBtn.disabled).toBe(false);

    // Sort by captureTime descending
    await fireEvent.change(sortBySel, { target: { value: "captureTime" } });
    await fireEvent.click(sortDirBtn);
    expect(changes.at(-1)?.sort).toEqual({ by: "captureTime", desc: true });

    // Clear resets filter but keeps sort
    await fireEvent.click(clearBtn);
    expect(changes.at(-1)?.filter).toEqual({});
    expect(changes.at(-1)?.sort).toEqual({ by: "captureTime", desc: true });
    expect(clearBtn.disabled).toBe(true);
  });

  it("remembers filter and sort per folder during the session", async () => {
    const onchange = vi.fn();
    const view = render(FilterBar, {
      folderId: "f1",
      cameras: ["Sony ILCE-7M4"],
      onchange,
    });

    const ratingSel = view.container.querySelector("[data-filter-rating]") as HTMLSelectElement;
    const sortBySel = view.container.querySelector("[data-sort-by]") as HTMLSelectElement;

    await fireEvent.change(ratingSel, { target: { value: "4" } });
    await fireEvent.change(sortBySel, { target: { value: "modifiedTime" } });

    // Switch to f2 with clean defaults
    await view.rerender({
      folderId: "f2",
      cameras: [],
      filter: {},
      sort: { by: "name", desc: false },
      onchange,
    });
    await tick();
    expect((view.container.querySelector("[data-filter-rating]") as HTMLSelectElement).value).toBe("any");
    expect((view.container.querySelector("[data-sort-by]") as HTMLSelectElement).value).toBe("name");

    // Switch back to f1 -> restores 4+ stars and modifiedTime sort
    await view.rerender({ folderId: "f1", cameras: ["Sony ILCE-7M4"], onchange });
    await tick();
    expect((view.container.querySelector("[data-filter-rating]") as HTMLSelectElement).value).toBe("4");
    expect((view.container.querySelector("[data-sort-by]") as HTMLSelectElement).value).toBe("modifiedTime");
  });

  it("has zero serious or critical axe accessibility violations", async () => {
    const { container } = render(FilterBar, {
      folderId: "f1",
      cameras: ["Sony ILCE-7M4"],
    });
    const results = await axe.run(container);
    const severe = results.violations.filter(
      (v) => v.impact === "serious" || v.impact === "critical",
    );
    expect(severe).toEqual([]);
  });
});
