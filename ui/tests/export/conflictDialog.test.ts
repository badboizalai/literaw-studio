// Name conflict prompt (REQ-P12-16): the safe answer has the focus, overwriting takes a deliberate click.
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import viJson from "../../../locales/vi.json";
import ConflictDialog from "../../src/lib/export/ConflictDialog.svelte";

afterEach(cleanup);

const text = viJson.common.export.conflict;

function open() {
  const onresolve = vi.fn();
  render(ConflictDialog, { props: { name: "DSC1.jpg", onresolve } });
  const dialog = document.querySelector<HTMLElement>('[role="alertdialog"]')!;
  const button = (label: string) => [...dialog.querySelectorAll("button")].find((b) => b.textContent === label)!;
  return { onresolve, dialog, button };
}

describe("ConflictDialog", () => {
  it("shows the file name, focuses Rename and ignores Escape", async () => {
    const { onresolve, dialog, button } = open();
    expect(dialog.textContent).toContain("DSC1.jpg");
    expect(document.activeElement).toBe(button(text.rename));
    await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(onresolve).not.toHaveBeenCalled();
    await fireEvent.click(button(text.rename));
    expect(onresolve).toHaveBeenCalledWith("rename", false);
  });

  it("overwrites every conflict only when both were chosen", async () => {
    const { onresolve, dialog, button } = open();
    await fireEvent.click(dialog.querySelector('input[type="checkbox"]')!);
    await fireEvent.click(button(text.overwrite));
    expect(onresolve).toHaveBeenCalledWith("overwrite", true);
  });
});
