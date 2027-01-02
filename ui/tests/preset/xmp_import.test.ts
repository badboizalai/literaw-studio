// TC-E2E-XMP-001
import { cleanup, fireEvent, render, within } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, expect, it, vi } from "vitest";
import { t, tTool } from "../../src/lib/i18n";
import { mockInvoke } from "../../src/lib/ipc/mock";
import PresetBrowser from "../../src/lib/preset/PresetBrowser.svelte";
import DialogHost from "../../src/lib/shell/hosts/DialogHost.svelte";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
afterEach(cleanup);

it("imports XMP through the picker, prompts for duplicates, and copies a path-free report", async () => {
  HTMLDialogElement.prototype.showModal ??= function () { this.open = true; };
  HTMLDialogElement.prototype.close ??= function () { this.open = false; };
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  const field = { crs: "Exposure2012", value: "0.50", groupKey: "common.xmp_import.field.basic" };
  const report = {
    mapped: [field], approximated: [], unsupported: [{ ...field, crs: "Look", value: "/private/name" }],
    unknown: [], clamped: [], invalid: [], info: [], coverage: 1, accuracy: "normal",
  };
  const imported = vi.fn(({ onDuplicate }) => ({
    status: onDuplicate === "keep_both" ? "imported" : "duplicate", presetId: "x_test", report,
  }));
  mockInvoke({
    "plugin:dialog|open": () => ["/private/preset.XMP"],
    preset_list: () => [],
    preset_amount_state: () => ({ active: false }),
    preset_import_xmp: imported,
  });
  const view = render(PresetBrowser, { store: { sessionId: "s" } });
  render(DialogHost);
  await fireEvent.click(view.getByRole("button", { name: tTool("preset.import.xmp", "label") }));
  await fireEvent.click(await view.findByRole("button", { name: t("common.xmp_import.report.keep_both") }));
  expect(imported).toHaveBeenLastCalledWith({ path: "/private/preset.XMP", onDuplicate: "keep_both" });
  const dialog = within(await view.findByRole("dialog"));
  expect(dialog.getAllByRole("tab")).toHaveLength(4);
  await fireEvent.click(dialog.getByRole("tab", { name: t("common.xmp_import.report.unsupported") }));
  expect(dialog.getByText("Look")).toBeTruthy();
  await fireEvent.click(dialog.getByRole("button", { name: t("common.xmp_import.report.copy") }));
  expect(writeText.mock.calls).toHaveLength(1);
  expect(writeText).toHaveBeenCalledWith(expect.not.stringContaining("/private/"));
  const { violations } = await axe.run(dialog.getByRole("tabpanel").parentElement!);
  expect(violations.map(({ id }) => id)).toEqual([]);
});
