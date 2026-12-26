import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { commands, events, type ParamMeta_Serialize, type Settings_Serialize } from "../../src/lib/ipc/bindings";
import { resolveTry } from "../../src/lib/guide/tryResolver";
import { t } from "../../src/lib/i18n";
import { settings } from "../../src/lib/settings/store.svelte";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";
import catalog from "../fixtures/param_catalog.raw.json";

afterEach(() => {
  cleanup();
  settings.value = null;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const marker = "[[try:edit.curve.point]]";
const file = "04-mau-sac-hsl-color-grading";
const guideHtml = '<h2 id="duong-cong">Đường cong</h2><button type="button" data-guide-try="edit.curve.point"></button>';

// TC-UNIT-GUIDE-006
it("renders try markers as safe buttons and preserves examples inside code", () => {
  const source = marker + "\n\n`" + marker + "`\n\n[[try:x\" onclick=\"alert(1)]]";
  const html = execFileSync(process.execPath, ["--input-type=module", "-e",
    'import { renderPage } from "../tools/guide-build/src/render/markdown.ts"; console.log(renderPage(process.argv[1], "").html);',
    source,
  ], { encoding: "utf8" });
  expect(html).toContain('<button type="button" data-guide-try="edit.curve.point"></button>');
  expect(html).toContain("<code>" + marker + "</code>");
  expect(html.match(/<button/g)).toHaveLength(1);
});

// TC-UNIT-GUIDE-006
it("reports unknown and malformed keys with a source location and accepts all three manifest key forms", () => {
  const srcDir = mkdtempSync(join(tmpdir(), "guide-try-"));
  try {
    mkdirSync(join(srcDir, "vi"));
    writeFileSync(join(srcDir, "vi", "01-try.md"), [
      "---", "title: Thử", "order: 1", "keywords: [thử]", "---", "## Thử {#try}", "",
      marker, "[[try:edit.wb.picker]]", "[[try:edit.basic.contrast]]",
      "[[try:edit.curve.unknown]]", "[[try:bad-key]]", "`[[try:example]]`",
    ].join("\n"));
    const result = spawnSync(process.execPath, [
      "../tools/guide-build/src/cli.ts", "lint", "--src", srcDir, "--json",
    ], { encoding: "utf8" });
    expect(result.status, result.stderr).toBe(1);
    const diagnostics = JSON.parse(result.stdout) as { level: string }[];
    expect(diagnostics.filter(({ level }) => level === "error")).toEqual([
      expect.objectContaining({ code: "GUIDE-TRY", file: "vi/01-try.md", line: 11 }),
      expect.objectContaining({ code: "GUIDE-TRY", file: "vi/01-try.md", line: 12 }),
    ]);
  } finally {
    rmSync(srcDir, { recursive: true, force: true });
  }
});

function openGuide(level: "basic" | "advanced", hasImage: boolean, width = 1366) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(300);
  vi.spyOn(commands, "appGetState").mockResolvedValue({
    status: "ok",
    data: { openSessions: hasImage ? [{ sessionId: "guide-session", imageId: "image", paramsVersion: 0 }] : [],
      runningJobs: [], safeMode: false },
  });
  vi.spyOn(commands, "devParamCatalog").mockResolvedValue({ status: "ok", data: catalog as ParamMeta_Serialize[] });
  vi.spyOn(commands, "devGetParams").mockResolvedValue({
    status: "ok", data: { params: {}, paramsVersion: 0, sourceKind: "raw" },
  });
  vi.spyOn(events.devParamsChanged, "listen").mockResolvedValue(() => {});
  const writeSettings = vi.spyOn(commands, "settingsSet");
  vi.stubGlobal("fetch", vi.fn(async (url: string) => url.endsWith("toc.json")
    ? Response.json({ buildHash: "try-test", pages: [{ file, title: "Màu sắc", sections: [] }] })
    : new Response(guideHtml)));
  settings.value = { ui: { level } } as Settings_Serialize;
  const view = render(AppShell);
  window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: file + "#duong-cong" } }));
  return { ...view, writeSettings };
}

// TC-UNIT-GUIDE-006
it.each([
  ["advanced", false, "common.guide.try_needs_image"],
  ["basic", true, "common.guide.try_needs_advanced"],
] as const)("blocks activation in %s with image=%s and shows the reason", async (level, hasImage, reason) => {
  const { findByRole, getByRole, writeSettings } = openGuide(level, hasImage);
  const button = await findByRole("button", { name: /Dùng thử/ });
  await waitFor(() => expect(button.getAttribute("title")).toBe(t(reason)));
  expect(button.getAttribute("aria-disabled")).toBe("true");
  await fireEvent.click(button);
  expect(getByRole("tab", { selected: true }).id).toBe("tab-library");
  expect(settings.value?.ui?.level).toBe(level);
  expect(writeSettings).not.toHaveBeenCalled();
});

// TC-UNIT-GUIDE-006
it.each([1366, 1920])("focuses the lazily mounted curve control at width %i", async (width) => {
  const { findByRole, container, writeSettings } = openGuide("advanced", true, width);
  const button = await findByRole("button", { name: /Dùng thử/ });
  await waitFor(() => expect(button.getAttribute("aria-disabled")).not.toBe("true"));
  await fireEvent.click(button);
  await waitFor(() => expect(document.activeElement?.getAttribute("data-help-key")).toBe("edit.curve.point"));
  expect(document.activeElement?.classList.contains("guide-try-highlight")).toBe(true);
  expect(container.querySelector("#tab-edit")?.getAttribute("aria-selected")).toBe("true");
  expect(Boolean(container.querySelector("[data-guide-drawer]"))).toBe(width === 1920);
  expect(settings.value?.ui?.level).toBe("advanced");
  expect(writeSettings).not.toHaveBeenCalled();
});

// TC-UNIT-GUIDE-006
it("honors a registered panel’s minimum and the current session catalog tier", () => {
  const registry = createPanelRegistry();
  registry.register({
    id: "edit.basic", toolKey: "edit.basic.exposure", module: "edit", region: "right",
    order: 0, minLevel: "basic", paramPaths: ["/tone"], component: async () => ({}),
  });
  const meta = (catalog as ParamMeta_Serialize[]).find((entry) => entry.path === "/tone/contrast")!;
  const session = { id: "session", catalog: [meta] };
  expect(resolveTry("edit.basic.contrast", session, registry, "oneclick")).toEqual({
    reason: "common.guide.try_needs_basic",
  });
  expect(resolveTry("edit.basic.contrast", { ...session, catalog: [{ ...meta, tier: "advanced" }] },
    registry, "basic")).toEqual({ reason: "common.guide.try_needs_advanced" });
  expect(resolveTry("edit.basic.contrast", session, registry, "basic")).toEqual({ panelId: "edit.basic" });
  expect(resolveTry("edit.curve.point", session, registry, "advanced")).toEqual({ reason: "common.shell.coming_soon" });
});
