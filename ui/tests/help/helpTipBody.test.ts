import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getHelpEntry } from "../../src/lib/help/content";
import HelpTipBody from "../../src/lib/help/HelpTipBody.svelte";
import { setLocale } from "../../src/lib/i18n";
import type { ToolKey } from "../../src/lib/i18n/keys.gen";
import { createShortcutRegistry, DEFAULT_SHORTCUTS } from "../../src/lib/shell/registry/shortcuts";
import viJson from "../../../locales/vi.json";

const slider = {
  defaultValue: 0,
  format: (v: number) => `${new Intl.NumberFormat("vi-VN", { minimumFractionDigits: 2 }).format(v)} EV`,
};
const show = (props: Partial<Parameters<typeof render<typeof HelpTipBody>>[1]> & object) =>
  render(HelpTipBody, {
    options: { key: "edit.basic.highlights" },
    level: 1,
    disabled: false,
    onguide: () => {},
    ...props,
  }).container;
const headings = (el: Element) => [...el.querySelectorAll("h4")].map((h) => h.textContent);

afterEach(async () => {
  cleanup();
  await setLocale("vi");
});

// TC-UNIT-HELP-003
describe("TC-UNIT-HELP-003 tier 1", () => {
  const spec = DEFAULT_SHORTCUTS.find((a) => a.actionId === "view.clipping")!;
  const key = spec.toolKey as ToolKey;
  const registry = () => {
    const r = createShortcutRegistry((k) => k);
    r.register({ ...spec, run: () => {} });
    return r;
  };

  it("shows bold label, short text and the slider default, without a shortcut line", () => {
    const el = show({ options: { key: "edit.basic.exposure", slider }, actions: [] });
    expect(el.querySelector("strong")!.textContent).toBe(viJson.edit.basic.exposure.label);
    expect(el.textContent).toContain(viJson.edit.basic.exposure.tooltip_short);
    expect(el.textContent).toContain("Mặc định: 0,00 EV · Nhấp đúp để đặt lại");
    expect(el.textContent).not.toContain("Phím tắt:");
    expect(el.querySelector("h4")).toBeNull();
  });

  it("takes the shortcut from the registry, following overrides", () => {
    const r = registry();
    expect(show({ options: { key }, actions: r.listActions() }).textContent).toContain("Phím tắt: J");
    cleanup();
    r.applyOverrides("literaw", { "view.clipping": ["Ctrl+KeyK"] });
    const el = show({ options: { key, shortcut: ["J"] }, actions: r.listActions() });
    expect(el.textContent).toContain("Phím tắt: Ctrl+K");
  });

  it("uses the default registry when no actions are passed", () => {
    expect(show({ options: { key } }).textContent).toContain("Phím tắt: J");
  });

  it("gives the lock reason only while disabled", () => {
    const options = { key: "edit.basic.exposure" as const, disabledReasonKey: "common.error.no_face" as const };
    expect(show({ options }).textContent).not.toContain("Tạm khóa:");
    cleanup();
    expect(show({ options, disabled: true }).textContent).toContain(`Tạm khóa: ${viJson.common.error.no_face}`);
  });
});

// TC-UNIT-HELP-005
describe("TC-UNIT-HELP-005 tier 2", () => {
  it("renders four <h4> blocks and follows a locale change in place", async () => {
    const el = show({ level: 2 });
    expect(headings(el)).toEqual(["Là gì", "Khi nào dùng", "Giá trị thường dùng", "Lưu ý"]);
    await setLocale("en");
    await tick();
    expect(headings(el)).toEqual(["What it is", "When to use", "Typical values", "Watch out"]);
    expect(el.textContent).not.toContain("When to use:");
  });

  it("shows an unlabelled tooltip_long as one block", () => {
    // Every shipped tooltip_long is labelled, so use a key without content (dev marker as raw text).
    const bare = "common.no_content" as ToolKey;
    const el = show({ options: { key: bare }, level: 2 });
    expect(getHelpEntry(bare).long.unstructured).toBe(true);
    expect(headings(el)).toEqual([]);
    expect(el.textContent).toContain("⟦common.no_content.tooltip_long⟧");
  });

  it("calls onguide from the guide button", async () => {
    const onguide = vi.fn();
    const el = show({ level: 2, onguide });
    await fireEvent.click(el.querySelector("button")!);
    expect(onguide).toHaveBeenCalledOnce();
  });

  it("memoises per (key, locale)", async () => {
    const vi1 = getHelpEntry("edit.basic.highlights");
    expect(getHelpEntry("edit.basic.highlights")).toBe(vi1);
    await setLocale("en");
    expect(getHelpEntry("edit.basic.highlights").label).not.toBe(vi1.label);
  });
});
