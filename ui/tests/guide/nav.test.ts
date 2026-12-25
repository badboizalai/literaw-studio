// TC-UNIT-GUIDE-005
import { expect, it } from "vitest";
import { createGuideNav } from "../../src/lib/guide/guideNav.svelte";

it("caps history at 50, traverses it and drops the forward branch on a new visit", async () => {
  const nav = createGuideNav(() => "vi", async (locale, ref) => ({
    ref, locale, html: "", draft: false, fallback: false, missing: false,
  }));
  for (let i = 0; i < 51; i++) await nav.open(`01-mot#phan-${i}`);
  expect(nav.history).toHaveLength(50);
  expect(nav.history[0]).toBe("01-mot#phan-1");
  await nav.back();
  expect(nav.current?.ref).toBe("01-mot#phan-49");
  await nav.forward();
  expect(nav.current?.ref).toBe("01-mot#phan-50");
  await nav.back();
  await nav.open("02-hai#phan-moi");
  expect(nav.canForward).toBe(false);
  expect(nav.history.at(-1)).toBe("02-hai#phan-moi");
});
