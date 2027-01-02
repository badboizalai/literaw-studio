import { readFile } from "node:fs/promises";
import { expect, type Page, type TestInfo } from "@playwright/test";
import vi from "../../locales/vi.json";
import en from "../../locales/en.json";
import meta from "../../locales/_meta.json";
import lock from "../../models/models.lock.json";
import { test } from "../../tools/bench/shell/fixture";
import { formatBytes } from "../../ui/src/lib/i18n/format";
import type { AiModelDto } from "../../ui/src/lib/ipc/bindings";

const shipped = lock.models.filter((model) => model.ship);

function requiredEnv(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`Set ${name} before running native AI verification`);
  return value;
}

async function invoke<T>(page: Page, command: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(({ command, args }) => {
    const win = window as unknown as {
      __TAURI_INTERNALS__: { invoke: (command: string, args: object) => Promise<T> };
    };
    // Return IPC error objects as values so the test can inspect their error codes.
    return win.__TAURI_INTERNALS__.invoke(command, args).catch((error: unknown) => error as T);
  }, { command, args });
}

async function absentModel(page: Page) {
  const modelId = requiredEnv("LITERAW_AI_E2E_MODEL");
  expect(shipped.some(({ id }) => id === modelId), "Expected a shipping QA model").toBe(true);
  const models = await invoke<AiModelDto[]>(page, "ai_models_list");
  expect(models).toEqual(expect.arrayContaining([
    expect.objectContaining({ id: modelId, state: "absent", bundled: false }),
  ]));
  const model = models.find(({ id }) => id === modelId);
  if (!model) throw new Error("The release lock must contain a downloadable QA model");
  return model;
}

async function capture<T>(info: TestInfo, name: string): Promise<T> {
  const text = await readFile(requiredEnv(name), "utf8");
  await info.attach(name, { body: text, contentType: "application/json" });
  return JSON.parse(text) as T;
}

test.setTimeout(90_000);

test.beforeEach(() => {
  expect(process.platform, "Windows WebView2 is required").toBe("win32");
  requiredEnv("SHELL_APP");
  expect(shipped.length, "The release lock must contain an approved shipping model").toBeGreaterThan(0);
});

// TC-E2E-AIRT-001
test("model download requires consent in Vietnamese and English", async ({ shell }, info) => {
  const model = await absentModel(shell);
  // Trigger the real model-required event through IPC until the Select Skin action calls it.
  for (const [locale, strings] of [["vi", vi], ["en", en]] as const) {
    const language = shell.locator(`[data-locale="${locale}"]`);
    await language.click();
    await expect(language).toHaveAttribute("aria-pressed", "true");
    expect(await invoke(shell, "ai_model_ensure", { modelId: model.id }))
      .toMatchObject({ state: "absent" });
    const copy = strings.common.dialog.model_download;
    const dialog = shell.getByRole("dialog", { name: copy.title });
    await expect(dialog.getByText(model.id, { exact: true })).toBeVisible();
    await expect(dialog.getByText(copy.privacy, { exact: true })).toBeVisible();
    await expect(dialog.getByText(copy.size.replace("{size}", formatBytes(model.sizeBytes, meta[locale].intl)), { exact: true })).toBeVisible();
    for (const kind of ["code", "weights", "dataset"] as const) {
      expect(model.licenses[kind]).toBeTruthy();
      await expect(dialog.getByText(copy[`license_${kind}`], { exact: true })
        .locator("xpath=following-sibling::dd[1]")).toHaveText(model.licenses[kind] ?? "");
    }
    if (locale === "vi") {
      await dialog.getByRole("button", { name: copy.cancel, exact: true }).click();
      await expect(dialog).toBeHidden();
    } else {
      await dialog.getByRole("button", { name: copy.download, exact: true }).click();
      await expect(dialog).toBeHidden({ timeout: 60_000 });
      await expect.poll(async () => invoke(shell, "ai_models_list")).toEqual(expect.arrayContaining([
        expect.objectContaining({ id: model.id, state: "ready" }),
      ]));
    }
  }
  // ETW/CDN and IPC timestamps must come from the same test invocation.
  const trace = await capture<{
    modelId: string; requestsBeforeConsent: number; downloadReplyMs: number;
    peakProgressPerSecond: number; terminalEvents: string[]; readyAfterDone: boolean;
  }>(info, "LITERAW_AI_CONSENT_CAPTURE");
  expect(trace.modelId).toBe(model.id);
  expect(trace.requestsBeforeConsent).toBe(0);
  expect(trace.downloadReplyMs).toBeGreaterThan(0);
  expect(trace.downloadReplyMs).toBeLessThanOrEqual(20);
  expect(trace.peakProgressPerSecond).toBeGreaterThan(0);
  expect(trace.peakProgressPerSecond).toBeLessThanOrEqual(10);
  expect(trace.terminalEvents).toEqual(["job://done"]);
  expect(trace.readyAfterDone).toBe(true);
});

// TC-E2E-AIRT-002
test("air-gapped M03/M04 produces identical masks without connections", async ({ shell }, info) => {
  const model = await absentModel(shell);
  expect(await invoke(shell, "settings_set", { patch: { locale: "vi", privacy: { air_gapped: true } } }))
    .toMatchObject({ locale: "vi", privacy: { air_gapped: true } });
  expect(await invoke(shell, "ai_model_download", { modelId: model.id })).toMatchObject({ code: "E_NETWORK_OFF" });
  expect(await invoke(shell, "ai_model_ensure", { modelId: model.id })).toMatchObject({ state: "absent" });
  const copy = vi.common.dialog.model_download;
  const dialog = shell.getByRole("dialog", { name: copy.title });
  await expect(dialog.getByRole("button", { name: copy.import_offline, exact: true })).toBeVisible();
  await expect(dialog.getByRole("button", { name: copy.download, exact: true })).toHaveCount(0);

  // QA exercises firewall/ETW and the native file picker outside WebView2.
  const trace = await capture<{
    firewallEnabled: boolean; connections: number; imageDataBytesSent: number;
    onlineMaskSha256: string; offlineMaskSha256: string;
    validPackImported: boolean; unknownPackError: string;
  }>(info, "LITERAW_AI_AIR_GAPPED_CAPTURE");
  expect(trace.firewallEnabled).toBe(true);
  expect(trace.connections).toBe(0);
  expect(trace.imageDataBytesSent).toBe(0);
  expect(trace.offlineMaskSha256).toMatch(/^[0-9a-f]{64}$/);
  expect(trace.offlineMaskSha256).toBe(trace.onlineMaskSha256);
  expect(trace.validPackImported).toBe(true);
  expect(trace.unknownPackError).toBe("E_MODEL_INTEGRITY");
});

// TC-E2E-AIRT-003
test("About lists the three licenses and attribution for every shipped model", async ({ shell }) => {
  await shell.locator("[data-settings]").click();
  const settings = shell.getByRole("dialog");
  await settings.getByRole("button", { name: vi.common.settings.section.about, exact: true }).click();
  const table = settings.getByRole("table", { name: vi.common.about.models.title });
  const notices = await readFile(requiredEnv("LITERAW_AI_RELEASE_NOTICES"), "utf8");
  const entries = notices.replaceAll("\r\n", "\n").split("\n\n");
  await expect(table.locator("tbody tr")).toHaveCount(shipped.length);
  for (const model of shipped) {
    const row = table.getByRole("row").filter({ has: shell.getByRole("rowheader", { name: model.id, exact: true }) });
    const cells = row.getByRole("cell");
    await expect(cells.nth(0)).toHaveText(model.version);
    const legal = [model.licenses.code.id, model.licenses.weights.id, model.licenses.dataset.id, model.attribution];
    for (const [index, value] of legal.entries()) {
      expect(value).toBeTruthy();
      await expect(cells.nth(index + 3)).toHaveText(value);
    }
    const entry = entries.find((block) => block.startsWith(`${model.id} ${model.version}\n`));
    expect(entry).toContain(`Model licenses: code: ${legal[0]}, weights: ${legal[1]}, dataset: ${legal[2]}`);
    expect(entry).toContain(`Attribution: ${model.attribution}`);
  }
});
