// TC-E2E-TEL-001 (component part): consent dialog and Settings > Privacy (SPEC-D06, REQ-D06-03, -04, -12, -19).
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import axe from "axe-core";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { initI18n, t, tTool } from "../../src/lib/i18n";
import type { Settings_Serialize } from "../../src/lib/ipc/bindings";
import ConsentDialog from "../../src/lib/privacy/ConsentDialog.svelte";
import { settingsRegistry } from "../../src/lib/settings/registry";
import Privacy from "../../src/lib/settings/sections/Privacy.svelte";
import { settings } from "../../src/lib/settings/store.svelte";

const set = vi.fn();
const get = vi.fn();
let setupVersion: number | null;
const status = (extra: object = {}) => ({
  telemetry: false, crash: false, telemetryAvailable: false, crashAvailable: true,
  airGapped: false, needsPrompt: true, consentVersion: null, ...extra,
});

beforeEach(() => {
  initI18n("vi");
  vi.resetAllMocks();
  setupVersion = 1;
  get.mockReturnValue(status());
  mockIPC((command, args) => {
    if (command === "onboarding_get_state") return { setupVersion };
    if (command === "priv_get_consent") return get();
    if (command === "priv_set_consent") {
      set(args);
      return { consentVersion: "1.0" };
    }
    throw new Error(command);
  }, { shouldMockEvents: true });
});

afterEach(async () => {
  cleanup();
  await Promise.resolve();
  settings.value = null;
  clearMocks();
});

const toggle = () =>
  screen.getByRole<HTMLInputElement>("checkbox", { name: tTool("common.settings.privacy.crash_reports", "label") });
const open = () => screen.findByRole("dialog", { name: t("common.privacy.dialog_title") });
const gone = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 20));
  await tick();
};

describe("consent dialog", () => {
  it("TC-E2E-TEL-001 starts unticked, focuses Later and passes axe", async () => {
    const view = render(ConsentDialog);
    await open();
    expect(toggle().checked).toBe(false);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("common.privacy.later") }));
    const { violations } = await axe.run(view.container, { rules: { "color-contrast": { enabled: false } } });
    expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });

  it("TC-E2E-TEL-001 Esc, Enter and Later keep everything off and record the answer once", async () => {
    for (const answer of [
      () => fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" }),
      () => fireEvent.keyDown(toggle(), { key: "Enter" }),
      () => fireEvent.click(screen.getByRole("button", { name: t("common.privacy.later") })),
    ]) {
      set.mockClear();
      render(ConsentDialog);
      await open();
      await fireEvent.click(toggle()); // ticked but not saved
      await answer();
      await gone();
      expect(set.mock.calls).toEqual([[{ telemetry: false, crash: false, source: "first_run_dialog" }]]);
      cleanup();
    }
  });

  it("TC-E2E-TEL-001 Save sends the ticked switch", async () => {
    render(ConsentDialog);
    await open();
    await fireEvent.click(toggle());
    await fireEvent.click(screen.getByRole("button", { name: t("common.privacy.save") }));
    await gone();
    expect(set).toHaveBeenCalledWith({ telemetry: false, crash: true, source: "first_run_dialog" });
  });

  it("TC-E2E-TEL-001 waits for the wizard to close", async () => {
    setupVersion = null;
    render(ConsentDialog);
    await settle();
    expect(screen.queryByRole("dialog")).toBeNull();
    window.dispatchEvent(new CustomEvent("onboarding_finished"));
    await open();
  });

  it("TC-E2E-TEL-001 does not show without needsPrompt (no DSN, or already answered)", async () => {
    get.mockReturnValue(status({ needsPrompt: false, crashAvailable: false }));
    render(ConsentDialog);
    await settle();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("TC-E2E-TEL-001 is put off, unrecorded, when the app is opened with a file", async () => {
    render(ConsentDialog);
    await open();
    await emit("app://open-paths", { paths: ["a.raf"] });
    await gone();
    window.dispatchEvent(new CustomEvent("onboarding_finished"));
    await settle();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(set).not.toHaveBeenCalled();
  });
});

describe("Settings > Privacy", () => {
  it("TC-E2E-TEL-001 is registered as section privacy, order 80", () => {
    const section = settingsRegistry.list("oneclick").find((s) => s.id === "privacy");
    expect(section?.order).toBe(80);
  });

  it("TC-E2E-TEL-001 hides the switch when the build has no DSN", async () => {
    get.mockReturnValue(status({ crashAvailable: false, needsPrompt: false }));
    render(Privacy);
    await screen.findByText(t("common.privacy.crash_unavailable"));
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("TC-E2E-TEL-001 turns reporting on from Settings", async () => {
    render(Privacy);
    await screen.findByRole("checkbox");
    get.mockReturnValue(status({ crash: true }));
    await fireEvent.click(toggle());
    expect(set).toHaveBeenCalledWith({ telemetry: false, crash: true, source: "settings" });
    await waitFor(() => expect(toggle().checked).toBe(true));
  });

  it("TC-E2E-TEL-001 Air-gapped keeps the stored choice visible and says why it is off", async () => {
    settings.value = { privacy: { crash_reports: true } } as Settings_Serialize;
    get.mockReturnValue(status({ airGapped: true, crash: false }));
    render(Privacy);
    await screen.findByText(t("common.privacy.air_gapped_note"));
    expect(toggle().checked).toBe(true);
  });
});
