// TC-PERF-SHELL-004: long tooltips are a separate chunk; help works before and after it arrives.
import { expect, it, vi } from "vitest";

it("fills in the long text once its chunk has loaded", async () => {
  vi.resetModules(); // tests/setup.ts has already loaded the chunk in the shared modules
  const { getHelpEntry } = await import("../../src/lib/help/content");
  const { loadLongMessages } = await import("../../src/lib/i18n/adapter.paraglide");

  const early = getHelpEntry("edit.basic.highlights");
  expect(early.short).not.toBe("");
  expect(early.long.raw).toBe("");

  await loadLongMessages();
  expect(getHelpEntry("edit.basic.highlights").long.raw).not.toBe("");
});
