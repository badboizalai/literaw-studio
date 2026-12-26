// TC-E2E-ONB-004 (component version): launcher actions and "turn hints back on" (AC-U07-10).
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import { t, tTool } from "../../src/lib/i18n";
import type { OnboardingState_Serialize } from "../../src/lib/ipc/bindings";
import { bootOnboarding } from "../../src/lib/onboarding";
import Launcher from "../../src/lib/onboarding/Launcher.svelte";
import Hints from "../../src/lib/settings/sections/Hints.svelte";
import MenuBar from "../../src/lib/shell/MenuBar.svelte";

const done: OnboardingState_Serialize = {
  schema: 1,
  setupVersion: 1,
  skipped: false,
  genres: [],
  coachMarksEnabled: false,
  coachMarksSeen: ["cm01", "cm02"],
};

const sample = { id: "s1" };

function ipc(samples: unknown[] = []) {
  const written: OnboardingState_Serialize[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "onboarding_get_state") return done;
    if (cmd === "onboarding_set_state") {
      written.push((args as { state: OnboardingState_Serialize }).state);
      return null;
    }
    if (cmd === "samples_list") return samples;
  });
  return written;
}

const button = (key: "launcher_setup" | "launcher_tour" | "launcher_coach_reset") =>
  screen.queryByRole("button", { name: tTool(`common.onboarding.${key}`, "label") });

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("Launcher", () => {
  // TC-E2E-ONB-004
  it("offers three actions; setup and tour close it first", async () => {
    ipc([sample]);
    const calls: string[] = [];
    render(Launcher, {
      onclose: () => calls.push("close"),
      onsetup: () => calls.push("setup"),
      onstarttour: () => calls.push("tour"),
    });
    await waitFor(() => expect(button("launcher_tour")).not.toBeNull());
    expect(button("launcher_coach_reset")).not.toBeNull();
    await fireEvent.click(button("launcher_setup")!);
    await fireEvent.click(button("launcher_tour")!);
    expect(calls).toEqual(["close", "setup", "close", "tour"]);
  });

  // TC-E2E-ONB-004
  it("hides the tour action without samples and closes on Escape", async () => {
    ipc([]);
    const onclose = vi.fn();
    render(Launcher, { onclose, onsetup: () => {}, onstarttour: () => {} });
    await new Promise((resolve) => setTimeout(resolve));
    expect(button("launcher_tour")).toBeNull();
    await fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(onclose).toHaveBeenCalledOnce();
  });

  // TC-E2E-ONB-004
  it.each([
    ["launcher", () => render(Launcher, { onclose: () => {}, onsetup: () => {} })],
    ["settings", () => render(Hints)],
  ])("turns hints back on from the %s", async (_, mount) => {
    const written = ipc();
    mount();
    await fireEvent.click(button("launcher_coach_reset")!);
    await screen.findByText(t("common.onboarding.coach_reset_done"));
    expect(written).toEqual([{ ...done, coachMarksEnabled: true, coachMarksSeen: [] }]);
  });

  // TC-E2E-ONB-004
  it("reopens the wizard with the state currently on disk", async () => {
    let onDisk = done;
    const controller = bootOnboarding({
      getState: async () => onDisk,
      loadWizard: async () => ({ default: {} as never }),
    });
    await controller.ready;
    onDisk = { ...done, coachMarksEnabled: true, coachMarksSeen: [] };
    await controller.openWizard();
    expect(controller.mode).toBe("wizard");
    expect(controller.state).toEqual(onDisk);
  });

  // TC-E2E-ONB-004
  it("runs the menu-only tour action from Help", async () => {
    const run = vi.fn();
    render(MenuBar, {
      actions: [{ actionId: "shell.tour", keys: [], scope: "global", toolKey: "common.shell.help", run }],
    });
    await fireEvent.click(screen.getByRole("menuitem", { name: t("common.menu.help.title") }));
    await fireEvent.click(screen.getByRole("menuitem", { name: t("common.menu.help.tour") }));
    expect(run).toHaveBeenCalledOnce();
  });
});
