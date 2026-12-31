// TC-UNIT-DEVUI-022 (REQ-U03-33, AC-U03-23): Develop warning banner CMP-11 —
// at most one banner at a time (latest wins), "Why?" opens guide anchor,
// "Dismiss" hides that warning for the session, non-blocking & accessible.
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, describe, expect, it, vi } from "vitest";
import WarningBanner, { developWarnings } from "../../src/lib/develop/WarningBanner.svelte";
import { t, tTool } from "../../src/lib/i18n";

afterEach(() => {
  cleanup();
  developWarnings.reset();
});

describe("WarningBanner (CMP-11)", () => {
  it("TC-UNIT-DEVUI-022 renders at most one banner (latest wins) and opens its guide anchor", async () => {
    const view = render(WarningBanner);
    expect(view.queryByRole("status")).toBeNull();

    developWarnings.show("highlights_clipped");
    await vi.waitFor(() => {
      expect(view.getAllByRole("status")).toHaveLength(1);
    });
    expect(view.getByRole("status").textContent).toContain(t("common.warning.highlights_clipped"));

    developWarnings.show("preset_strong");
    await vi.waitFor(() => {
      expect(view.getByRole("status").textContent).toContain(t("common.warning.preset_strong"));
    });
    expect(view.getAllByRole("status")).toHaveLength(1);
    expect(view.getByRole("status").textContent).not.toContain(t("common.warning.highlights_clipped"));

    const opened: unknown[] = [];
    const onGuide = (e: Event) => opened.push((e as CustomEvent).detail);
    window.addEventListener("help:open-guide", onGuide);
    try {
      await fireEvent.click(view.getByRole("button", { name: t("common.button.learn_more") }));
    } finally {
      window.removeEventListener("help:open-guide", onGuide);
    }
    expect(opened).toEqual([
      { anchor: tTool("preset.card.amount", "guide_anchor"), sourceKey: "preset.card.amount" },
    ]);
  });

  it("TC-UNIT-DEVUI-022 dismissing hides that warning for the session but allows other warnings", async () => {
    const view = render(WarningBanner);
    developWarnings.show("highlights_clipped");
    await vi.waitFor(() => expect(view.getByRole("status")).toBeTruthy());

    await fireEvent.click(view.getByRole("button", { name: t("common.button.skip") }));
    expect(view.queryByRole("status")).toBeNull();

    // Emitting the dismissed warning again in the same session stays hidden.
    developWarnings.show("highlights_clipped");
    expect(view.queryByRole("status")).toBeNull();

    // A different warning still displays and supports custom anchor via event.
    window.dispatchEvent(
      new CustomEvent("develop:warning", {
        detail: { id: "shadows_clipped", anchor: "03-chinh-sua-co-ban#phoi-sang-va-tone" },
      }),
    );
    await vi.waitFor(() => expect(view.getByRole("status")).toBeTruthy());
    expect(view.getByRole("status").textContent).toContain(t("common.warning.shadows_clipped"));

    const opened: unknown[] = [];
    const onGuide = (e: Event) => opened.push((e as CustomEvent).detail);
    window.addEventListener("help:open-guide", onGuide);
    try {
      await fireEvent.click(view.getByRole("button", { name: t("common.button.learn_more") }));
    } finally {
      window.removeEventListener("help:open-guide", onGuide);
    }
    expect(opened).toEqual([
      { anchor: "03-chinh-sua-co-ban#phoi-sang-va-tone", sourceKey: "view.clipping.warning" },
    ]);
  });

  it("TC-UNIT-DEVUI-022 has non-blocking status role, icon, and 0 serious/critical axe violations", async () => {
    const view = render(WarningBanner);
    developWarnings.show("highlights_clipped");
    await vi.waitFor(() => expect(view.getByRole("status")).toBeTruthy());

    const banner = view.getByRole("status");
    expect(banner.getAttribute("aria-live")).toBe("polite");
    expect(banner.getAttribute("data-warning")).toBe("highlights_clipped");
    expect(banner.querySelector("[aria-hidden='true']")).not.toBeNull();

    const { violations } = await axe.run(view.container, { rules: { region: { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
});
