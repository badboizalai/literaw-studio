// TC-INT-LOG-003, TC-INT-LOG-004: CrashNotice & DiagnosticsDialog skeleton UI (T-F06-11).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../../locales/en.json";
import viJson from "../../../../locales/vi.json";
import { setLocale } from "../i18n";
import CrashNotice from "./CrashNotice.svelte";
import DiagnosticsDialog from "./DiagnosticsDialog.svelte";

let calls: [string, unknown][];

const flush = async () => {
  await new Promise((r) => setTimeout(r));
  await tick();
};

const sampleReports = [
  {
    id: "20261226-panic",
    kind: "panic" as const,
    at: "2026-12-26T08:00:00Z",
    hasMinidump: false,
    bytes: 2048,
  },
];

const basePreview = [
  { pathInZip: "manifest.json", kind: "manifest", bytes: 256, textPreview: '{"version":1}' },
  { pathInZip: "system.json", kind: "system", bytes: 512, textPreview: '{"os":"windows"}' },
  { pathInZip: "logs/literaw-20261226-0.jsonl", kind: "log", bytes: 4096, textPreview: '{"level":"INFO"}' },
];

const minidumpItem = {
  pathInZip: "crash/20261226.dmp",
  kind: "minidump",
  bytes: 1048576,
  textPreview: null,
};

beforeEach(() => {
  calls = [];
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "app_diagnostics_preview") {
      const { includeMinidump } = (args ?? {}) as { includeMinidump?: boolean };
      return includeMinidump ? [...basePreview, minidumpItem] : basePreview;
    }
    if (cmd === "app_diagnostics_create") {
      return "/tmp/literaw-diagnostics-20261226.zip";
    }
    if (cmd === "app_crash_dismiss") {
      return null;
    }
    return null;
  });
});

afterEach(async () => {
  cleanup();
  await flush();
  clearMocks();
  await setLocale("vi");
});

// TC-INT-LOG-003
describe("CrashNotice", () => {
  it("hides the Send button when crashReportsConsent is false (default) and shows it when true", async () => {
    const { container, rerender } = render(CrashNotice, {
      reports: sampleReports,
      crashReportsConsent: false,
    });
    await flush();

    const buttonsOff = [...container.querySelectorAll("button")].map((b) => b.textContent?.trim());
    expect(buttonsOff).not.toContain(viJson.common.crash.send);
    expect(buttonsOff).toContain(viJson.common.crash.view);
    expect(buttonsOff).toContain(viJson.common.crash.create_bundle);
    expect(buttonsOff).toContain(viJson.common.crash.dismiss);
    expect(buttonsOff).toContain(viJson.common.button.close);

    await rerender({ reports: sampleReports, crashReportsConsent: true });
    await flush();
    const buttonsOn = [...container.querySelectorAll("button")].map((b) => b.textContent?.trim());
    expect(buttonsOn).toContain(viJson.common.crash.send);
  });

  it("closes on Escape and shows safe mode banner when safeMode is true", async () => {
    const onClose = vi.fn();
    const { container } = render(CrashNotice, {
      reports: sampleReports,
      safeMode: true,
      onClose,
    });
    await flush();

    const status = container.querySelector('[role="status"]');
    expect(status?.textContent).toContain(viJson.common.safe_mode.banner);

    const panel = container.querySelector<HTMLElement>('[role="alertdialog"]')!;
    await fireEvent.keyDown(panel, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);

    await setLocale("en");
    await tick();
    expect(status?.textContent).toContain(en.common.safe_mode.banner);
  });
});

// TC-INT-LOG-004
describe("DiagnosticsDialog", () => {
  it("loads and displays the preview file list and text preview", async () => {
    const { container } = render(DiagnosticsDialog, {
      open: true,
      destDir: "/tmp",
    });
    await flush();

    expect(calls.some(([cmd, args]) => cmd === "app_diagnostics_preview" && (args as { includeMinidump: boolean }).includeMinidump === false)).toBe(true);
    const text = container.textContent ?? "";
    expect(text).toContain("manifest.json");
    expect(text).toContain("system.json");
    expect(text).toContain("logs/literaw-20261226-0.jsonl");
    expect(text).not.toContain("crash/20261226.dmp");
    expect(text).toContain(viJson.common.diagnostics.preview);
  });

  it("reloads preview with minidump when checkbox is toggled and creates bundle", async () => {
    const { container } = render(DiagnosticsDialog, {
      open: true,
      destDir: "/tmp",
    });
    await flush();

    const checkbox = container.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    await fireEvent.click(checkbox);
    await flush();

    expect(container.textContent).toContain("crash/20261226.dmp");
    expect(container.textContent).toContain(viJson.common.diagnostics.include_minidump_warning);

    const createBtn = [...container.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === viJson.common.diagnostics.create_button.label,
    )!;
    await fireEvent.click(createBtn);
    await flush();

    expect(calls.some(([cmd]) => cmd === "app_diagnostics_create")).toBe(true);
    expect(container.textContent).toContain(viJson.common.diagnostics.saved);
  });

  it("shows the error when creating the bundle fails", async () => {
    mockIPC((cmd) => {
      if (cmd === "app_diagnostics_create") throw { code: "E_UNKNOWN", messageKey: "common.crash.title" };
      return basePreview;
    });
    const { container } = render(DiagnosticsDialog, { open: true, destDir: "/tmp" });
    await flush();

    const createBtn = [...container.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === viJson.common.diagnostics.create_button.label,
    )!;
    await fireEvent.click(createBtn);
    await flush();

    expect(container.querySelector('[role="alert"]')?.textContent).toContain(viJson.common.crash.title);
    expect(container.textContent).not.toContain(viJson.common.diagnostics.saved);
  });
});
