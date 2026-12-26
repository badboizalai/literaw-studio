import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cleanup, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import GuidePage from "../../src/lib/guide/GuidePage.svelte";
import { effectiveShortcuts } from "../../src/lib/help/HelpTipBody.svelte";
import { setLocale, t } from "../../src/lib/i18n";
import { settings } from "../../src/lib/settings/store.svelte";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { createPanelRegistry } from "../../src/lib/shell/registry/panels";
import { createShortcutRegistry, DEFAULT_SHORTCUTS } from "../../src/lib/shell/registry/shortcuts";

afterEach(async () => {
  cleanup();
  settings.value = null;
  await setLocale("vi");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

// TC-UNIT-GUIDE-009
it("renders shortcut blocks safely and preserves examples in code", () => {
  const source = [
    "[[shortcuts:edit]]",
    "",
    "`[[shortcuts:edit]]`",
    "",
    '[[shortcuts:x" onclick="alert(1)]]',
  ].join("\n");
  const html = execFileSync(
    process.execPath,
    [
      "--input-type=module",
      "-e",
      'import { renderPage } from "../tools/guide-build/src/render/markdown.ts"; console.log(renderPage(process.argv[1], "").html);',
      source,
    ],
    { encoding: "utf8" },
  );
  expect(html).toContain('<div data-guide-shortcuts="edit"></div>');
  expect(html).toContain("<code>[[shortcuts:edit]]</code>");
  expect(html.match(/data-guide-shortcuts=/g)).toHaveLength(1);
  expect(html).not.toContain('onclick="alert(1)"');
});

// TC-UNIT-GUIDE-009
it("lints shortcut scopes against shortcuts.default.json with file:line", () => {
  const srcDir = mkdtempSync(join(tmpdir(), "guide-shortcuts-"));
  try {
    mkdirSync(join(srcDir, "vi"));
    writeFileSync(
      join(srcDir, "vi", "01-keys.md"),
      [
        "---",
        "title: Phím tắt",
        "order: 1",
        "keywords: [phím tắt]",
        "---",
        "## Bảng {#bang}",
        "",
        "[[shortcuts:global]]",
        "",
        "[[shortcuts:library]]",
        "",
        "[[shortcuts:edit]]",
        "",
        "[[shortcuts:unknown]]",
        "",
        "[[shortcuts:bad-scope]]",
        "",
        "`[[shortcuts:ignored]]`",
      ].join("\n"),
    );
    const result = spawnSync(
      process.execPath,
      ["../tools/guide-build/src/cli.ts", "lint", "--src", srcDir, "--json"],
      { encoding: "utf8" },
    );
    expect(result.status, result.stderr).toBe(1);
    const diagnostics = JSON.parse(result.stdout) as { code: string; level: string; file: string; line: number }[];
    expect(diagnostics.filter(({ level }) => level === "error")).toEqual([
      expect.objectContaining({ code: "GUIDE-SHORTCUT-SCOPE", file: "vi/01-keys.md", line: 14 }),
      expect.objectContaining({ code: "GUIDE-SHORTCUT-SCOPE", file: "vi/01-keys.md", line: 16 }),
    ]);
  } finally {
    rmSync(srcDir, { recursive: true, force: true });
  }
});

// TC-UNIT-GUIDE-009
it("renders live scope table with <th scope>, updates on applyOverrides and locale switch", async () => {
  const shortcutRegistry = createShortcutRegistry((toolKey) => t(`${toolKey}.label`));
  for (const spec of DEFAULT_SHORTCUTS) {
    shortcutRegistry.register({ ...spec, run: () => {} });
  }

  const { container } = render(GuidePage, {
    props: {
      entry: {
        ref: "11-phim-tat#bang-phim-tat",
        locale: "vi",
        shownLocale: "vi",
        fallback: false,
        draft: false,
        missing: false,
        html: '<h2 id="bang-phim-tat">Bảng phím tắt</h2><div data-guide-shortcuts="edit"></div>',
        offsetRatio: 0,
      },
      onopen: () => {},
      registry: createPanelRegistry(),
      level: "basic",
      ontry: () => {},
      shortcuts: shortcutRegistry,
    },
  });

  await waitFor(() => expect(container.querySelector('[data-guide-shortcuts="edit"] table')).not.toBeNull());
  const host = container.querySelector('[data-guide-shortcuts="edit"]')!;
  const colHeaders = [...host.querySelectorAll('thead th[scope="col"]')].map((el) => el.textContent);
  expect(colHeaders).toEqual([t("common.menu.tools"), t("common.tooltip.shortcut")]);

  const rows = [...host.querySelectorAll("tbody tr[data-action]")];
  expect(rows.map((r) => r.getAttribute("data-action"))).toEqual(["view.clipping", "edit.auto"]);
  expect(host.querySelector('tr[data-action="edit.auto"] th[scope="row"]')?.textContent).toBe(
    t("edit.basic.auto.label"),
  );
  expect(host.querySelector('tr[data-action="edit.auto"] kbd')?.textContent).toBe("Ctrl+KeyU");

  // AC-U06-13: applyOverrides updates the live table without rebuilding guide.
  shortcutRegistry.applyOverrides("literaw", { "edit.auto": ["Ctrl+Alt+KeyU"] });
  await waitFor(() =>
    expect(host.querySelector('tr[data-action="edit.auto"] kbd')?.textContent).toBe("Ctrl+Alt+KeyU"),
  );

  // Locale switch updates headers and action labels.
  await setLocale("en");
  await waitFor(() => {
    expect([...host.querySelectorAll('thead th[scope="col"]')].map((el) => el.textContent)).toEqual([
      t("common.menu.tools"),
      t("common.tooltip.shortcut"),
    ]);
    expect(host.querySelector('tr[data-action="edit.auto"] th[scope="row"]')?.textContent).toBe(
      t("edit.basic.auto.label"),
    );
  });
});

// TC-UNIT-GUIDE-009
it("hydrates [[shortcuts:global]] inside AppShell from the bound ShortcutRegistry", async () => {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1920);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(300);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url.endsWith("toc.json")
        ? Response.json({
            buildHash: "shortcuts-test",
            pages: [{ file: "11-phim-tat", title: "Phím tắt", sections: [] }],
          })
        : new Response('<h2 id="bang-phim-tat">Bảng phím tắt</h2><div data-guide-shortcuts="global"></div>'),
    ),
  );

  const { container } = render(AppShell);
  window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "11-phim-tat#bang-phim-tat" } }));

  await waitFor(() =>
    expect(container.querySelector('[data-guide-shortcuts="global"] tr[data-action="file.export"] kbd')?.textContent).toBe(
      "Ctrl+KeyE",
    ),
  );

  effectiveShortcuts.registry!.applyOverrides("lightroom", {});
  await waitFor(() =>
    expect(container.querySelector('[data-guide-shortcuts="global"] tr[data-action="file.export"] kbd')?.textContent).toBe(
      "Ctrl+Shift+KeyE",
    ),
  );
});

// TC-UNIT-GUIDE-009
it("uses live shortcut blocks in vi/11-phim-tat.md", () => {
  const md = readFileSync("../docs/05-ux/user-guide/vi/11-phim-tat.md", "utf8");
  expect(md).toContain("[[shortcuts:global]]");
  expect(md).toContain("[[shortcuts:library]]");
  expect(md).toContain("[[shortcuts:edit]]");
});
