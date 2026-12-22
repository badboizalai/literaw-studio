// TC-UNIT-SHELL-012: toast queue, auto-close, undo, dialog focus trap, IpcError mapping (AC-U01-16).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import DialogHost, { dialogs } from "../../src/lib/shell/hosts/DialogHost.svelte";
import ToastHost, { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";
import { showIpcError } from "../../src/lib/shell/hosts/showIpcError";
import viJson from "../../../locales/vi.json";

const shown = () => [...document.querySelectorAll("[data-toast]")];
const dialog = () => document.querySelector<HTMLElement>('[role="alertdialog"]');
const buttons = () => [...dialog()!.querySelectorAll("button")];
const press = (key: string, init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });
const spec = {
  titleKey: "common.dialog.confirm_reset.title",
  bodyKey: "common.dialog.confirm_reset.body",
  primaryKey: "common.button.reset",
  cancelKey: "common.button.cancel",
};

beforeEach(() => {
  vi.useFakeTimers();
  render(ToastHost);
  render(DialogHost);
});
afterEach(async () => {
  while (dialog()) await press("Escape"); // drain the module-level queue
  toasts.clear();
  cleanup();
  vi.useRealTimers();
});

describe("TC-UNIT-SHELL-012 hosts", () => {
  it("shows at most 3 toasts for 5 warnings, each closing 3 s after it appears; fatal opens a dialog", async () => {
    // Shaped like a wire IpcError, `detail` included.
    const warning = { code: "E_TIMEOUT", messageKey: "common.error.timeout", severity: "warning" as const, detail: "SECRET" };
    for (let i = 0; i < 5; i++) showIpcError(warning);
    const fatal = { ...warning, code: "E_API_VERSION", messageKey: "common.error.api_version", severity: "fatal" as const };
    showIpcError(fatal);
    await tick();
    expect(shown()).toHaveLength(3);
    expect(shown()[0].textContent).toContain(viJson.common.error.timeout);
    expect(dialog()!.textContent).toContain(viJson.common.error.api_version);
    expect(document.body.innerHTML).not.toContain("SECRET");

    await vi.advanceTimersByTimeAsync(2800);
    expect(shown()).toHaveLength(3);
    await vi.advanceTimersByTimeAsync(400);
    expect(shown()).toHaveLength(2); // the queued two take the free slots
    await vi.advanceTimersByTimeAsync(3000);
    expect(shown()).toHaveLength(0);
  });

  it("keeps error toasts until closed", async () => {
    toasts.show({ messageKey: "common.error.oom", severity: "error" });
    await tick();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(shown()).toHaveLength(1);
    await fireEvent.click(shown()[0].querySelector("button")!);
    expect(shown()).toHaveLength(0);
  });

  it("offers undo only when supported, runs it once and closes the toast", async () => {
    const undo = vi.fn();
    toasts.show({ messageKey: "common.toast.pasted", severity: "info", undo });
    toasts.show({ messageKey: "common.toast.preset_applied", params: { name: "Film" }, severity: "info" });
    await tick();
    expect(shown().map((t) => t.querySelectorAll("button").length)).toEqual([2, 1]);
    expect(shown()[1].textContent).toContain("Film");
    await fireEvent.click(shown()[0].querySelector("button")!);
    expect(undo).toHaveBeenCalledTimes(1);
    expect(shown()).toHaveLength(1);
  });

  it("traps focus, orders Primary then Cancel, closes on Esc and restores focus", async () => {
    const opener = document.body.appendChild(document.createElement("button"));
    opener.focus();
    const leaked = vi.fn();
    window.addEventListener("keydown", leaked);
    const answer = dialogs.confirm(spec);
    await tick();
    const [primary, cancel] = buttons();
    expect([primary.textContent, cancel.textContent]).toEqual([
      viJson.common.button.reset,
      viJson.common.button.cancel,
    ]);
    expect(document.activeElement).toBe(primary);
    await press("Tab");
    expect(document.activeElement).toBe(cancel);
    await press("Tab");
    expect(document.activeElement).toBe(primary);
    await press("Tab", { shiftKey: true });
    expect(document.activeElement).toBe(cancel);
    await press("F6");
    await press("Escape");
    await expect(answer).resolves.toBe(false);
    await tick();
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(leaked).not.toHaveBeenCalled();
    window.removeEventListener("keydown", leaked);
    opener.remove();
  });

  it("resolves true on Primary, focuses Cancel for danger, and queues a second dialog", async () => {
    const first = dialogs.confirm(spec);
    const second = dialogs.confirm({ ...spec, danger: true });
    await tick();
    await fireEvent.click(buttons()[0]);
    await expect(first).resolves.toBe(true);
    await tick();
    expect(document.activeElement).toBe(buttons()[1]);
    await fireEvent.click(buttons()[1]);
    await expect(second).resolves.toBe(false);
  });
});
