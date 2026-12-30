import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { SvelteMap } from "svelte/reactivity";
import type { ToolKey } from "../../../i18n/keys.gen";
import { commands } from "../../../ipc/bindings";
import MaskPanel from "../MaskPanel.svelte";

// Fixture keys exercise the tooltip contract without adding production catalog entries.
const toolKeys = {
  rename: "preset.save.name",
  remove: "library.file.delete",
  duplicate: "edit.mask.radial",
  reorder: "edit.mask.linear",
  add: "edit.mask.brush",
  subtract: "edit.mask.add_subtract",
  intersect: "edit.mask.invert",
} satisfies Record<string, ToolKey>;

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

// TC-E2E-MASK-002 — keyboard-driven create and rename using the panel's IPC boundary.
it("creates, selects, and renames a radial mask", async () => {
  const params = new SvelteMap<string, unknown>();
  const create = vi.spyOn(commands, "maskCreate").mockImplementation(async (_id, mask) => {
    params.set("/masks", [{ id: "m1", ...(mask as object) }]);
    return { status: "ok", data: { maskId: "m1", paramsVersion: 1 } };
  });
  const rename = vi.spyOn(commands, "maskRename").mockResolvedValue({
    status: "ok", data: { paramsVersion: 2 },
  });
  const { getAllByRole, getByRole } = render(MaskPanel, { sessionId: "edit1", store: params, toolKeys });
  // Native buttons use click for Enter and Space activation.
  await fireEvent.click(getByRole("button", { name: "Mask hình tròn" }));
  const name = await waitFor(() => getByRole("textbox", { name: /preset/i }));
  expect(create).toHaveBeenCalledWith("edit1", expect.objectContaining({ type: "radial", c: [0.5, 0.5] }));
  expect(getAllByRole("button", { name: "Mask hình tròn", pressed: true })).toHaveLength(1);
  await fireEvent.input(name, { target: { value: "Ánh sáng" } });
  await fireEvent.submit(name.closest("form")!);
  expect(rename).toHaveBeenCalledWith("edit1", "m1", "Ánh sáng");
});

// TC-E2E-MASK-002 — component composition dispatches the selected operation and shape.
it("adds a brush component with the selected combination operator", async () => {
  const params = new SvelteMap<string, unknown>([["/masks", [{ id: "m1", type: "radial" }]]]);
  const append = vi.spyOn(commands, "maskComponentAdd").mockResolvedValue({
    status: "ok", data: { cid: "c1", paramsVersion: 2 },
  });
  const { getByRole } = render(MaskPanel, { sessionId: "edit1", store: params, selectedId: "m1", toolKeys });
  const operation = getByRole("combobox");
  await fireEvent.change(operation, { target: { value: "intersect" } });
  await fireEvent.click(getByRole("group", { name: "Thêm mặt nạ" }).querySelector("button")!);
  expect(append).toHaveBeenCalledWith("edit1", "m1", { type: "brush", op: "intersect" });
});
