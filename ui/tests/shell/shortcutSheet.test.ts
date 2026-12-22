// TC-UNIT-SHELL-008: tìm không dấu trong bảng phím tắt; đổi locale khi đang mở (AC-U01-10, REQ-U01-12).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { setLocale, t } from "../../src/lib/i18n";
import ShortcutSheet from "../../src/lib/shell/hosts/ShortcutSheet.svelte";
import { fold } from "../../src/lib/text/fold";

// Registry giả: label theo locale hiện tại; độc lập với nhãn toolKey của shell.
const registry = {
  list: (locale: string) => [
    {
      scope: "global",
      actionId: "edit.undo",
      label: locale === "en" ? t("common.menu.edit.undo") : "Hoàn tác",
      keys: ["Ctrl+KeyZ"],
    },
    { scope: "library", actionId: "library.rate_0", label: "Chấm 0 sao", keys: ["Digit0"] },
  ],
};

afterEach(async () => {
  cleanup();
  await setLocale("vi");
});

const rowsOf = (container: HTMLElement) =>
  [...container.querySelectorAll<HTMLElement>("[data-action]")].map((r) => r.dataset.action);

describe("TC-UNIT-SHELL-008 bảng phím tắt", () => {
  it("'hoan tac' tìm ra 'Hoàn tác' và bỏ dòng không khớp", async () => {
    const { container } = render(ShortcutSheet, { props: { registry, onclose: () => {} } });
    expect(rowsOf(container)).toEqual(["edit.undo", "library.rate_0"]);
    const search = container.querySelector<HTMLInputElement>('input[type="search"]')!;
    await fireEvent.input(search, { target: { value: "hoan tac" } });
    expect(rowsOf(container)).toEqual(["edit.undo"]);
    expect(container.querySelector('[data-action="edit.undo"]')?.textContent).toContain("Hoàn tác");
  });

  it("đổi locale khi đang mở làm nhãn đổi theo, không cần mở lại", async () => {
    const { container } = render(ShortcutSheet, { props: { registry, onclose: () => {} } });
    expect(container.querySelector('[data-action="edit.undo"]')?.textContent).toContain("Hoàn tác");
    await setLocale("en");
    expect(container.querySelector('[data-action="edit.undo"]')?.textContent).toContain("Undo");
  });

  it("fold: bỏ dấu, đ→d, chữ thường", () => {
    expect(fold("Hoàn tác")).toBe("hoan tac");
    expect(fold("Đóng ĐỊA")).toBe("dong dia");
  });
});
