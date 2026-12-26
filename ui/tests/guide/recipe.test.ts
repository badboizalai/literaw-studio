import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { commands, events, type ParamMeta_Serialize, type Settings_Serialize } from "../../src/lib/ipc/bindings";
import { t } from "../../src/lib/i18n";
import { settings } from "../../src/lib/settings/store.svelte";
import AppShell from "../../src/lib/shell/AppShell.svelte";
import { toasts } from "../../src/lib/shell/hosts/ToastHost.svelte";
import catalog from "../fixtures/param_catalog.raw.json";

afterEach(() => {
  cleanup();
  toasts.clear();
  settings.value = null;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const id = "portrait_soft_bright";
const recipe = JSON.parse(readFileSync(`../docs/05-ux/user-guide/recipes/${id}.json`, "utf8")) as {
  patch: Record<string, unknown>;
};
const file = "03-chinh-sua-co-ban";
const guideHtml = `<h2 id="tong">Tông</h2><section data-guide-recipe="${id}"><p>mô tả</p></section>`;

// TC-UNIT-GUIDE-007
it("lints recipes: schema, unknown path, range, missing file and missing name", () => {
  const srcDir = mkdtempSync(join(tmpdir(), "guide-recipe-"));
  const write = (name: string, value: object) => writeFileSync(join(srcDir, "recipes", `${name}.json`), JSON.stringify(value));
  const base = (name: string, patch: object) => ({
    id: name, nameKey: `common.guide.recipe.${name}`, sourceKinds: ["raw", "rgb"], patch,
  });
  try {
    mkdirSync(join(srcDir, "vi"));
    mkdirSync(join(srcDir, "recipes"));
    writeFileSync(join(srcDir, "vi", "01-r.md"), [
      "---", "title: Thử", "order: 1", "keywords: [thử]", "---", "## Thử {#try}", "",
      `> ok {recipe=${id}}`, "", "> gone {recipe=no_such}",
    ].join("\n"));
    write(id, base(id, recipe.patch));
    write("bad_path", base(id, { tone: { nope: 1 } }));
    write("cream_bright", base("cream_bright", { tone: { contrast: 101, shadows: null } }));
    write("unnamed", { ...base("unnamed", { exposure: { ev: 1 } }), extra: true });
    const result = spawnSync(process.execPath, ["../tools/guide-build/src/cli.ts", "lint", "--src", srcDir, "--json"],
      { encoding: "utf8" });
    expect(result.status, result.stderr).toBe(1);
    const errors = (JSON.parse(result.stdout) as { code: string; file: string; line: number; message: string }[])
      .filter((d) => d.code === "GUIDE-RECIPE");
    const of = (name: string) => errors.filter((d) => d.file === `recipes/${name}.json`).map((d) => d.message).join("\n");
    expect(errors.filter((d) => d.file.startsWith("vi/"))).toEqual([
      expect.objectContaining({ file: "vi/01-r.md", line: 10 }),
    ]);
    expect(of(id)).toBe("");
    expect(of("bad_path")).toContain("/tone/nope");
    expect(of("bad_path")).toContain("id");
    expect(of("cream_bright")).toContain("/tone/contrast");
    expect(of("cream_bright")).toContain("/tone/shadows");
    expect(of("unnamed")).toContain("extra");
    expect(of("unnamed")).toContain("common.guide.recipe.unnamed");
  } finally {
    rmSync(srcDir, { recursive: true, force: true });
  }
});

function openGuide(hasImage: boolean, served: object = recipe) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1920);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(300);
  vi.spyOn(commands, "appGetState").mockResolvedValue({
    status: "ok",
    data: { openSessions: hasImage ? [{ sessionId: "recipe-session", imageId: "image", paramsVersion: 0 }] : [],
      runningJobs: [], safeMode: false },
  });
  vi.spyOn(commands, "devParamCatalog").mockResolvedValue({ status: "ok", data: catalog as ParamMeta_Serialize[] });
  vi.spyOn(commands, "devGetParams").mockResolvedValue({
    status: "ok", data: { params: {}, paramsVersion: 0, sourceKind: "raw" },
  });
  vi.spyOn(events.devParamsChanged, "listen").mockResolvedValue(() => {});
  const set = vi.spyOn(commands, "devSetParams").mockResolvedValue({ status: "ok", data: 1 as never });
  const undo = vi.spyOn(commands, "devUndo").mockResolvedValue({ status: "ok", data: {} as never });
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    if (url.endsWith("toc.json")) return Response.json({ buildHash: "recipe-test", pages: [{ file, title: "Sửa", sections: [] }] });
    if (url.endsWith(`recipes/${id}.json`)) {
      return Response.json({ id, nameKey: `common.guide.recipe.${id}`, sourceKinds: ["raw", "rgb"], ...served });
    }
    return new Response(guideHtml);
  }));
  settings.value = { ui: { level: "basic" } } as Settings_Serialize;
  const view = render(AppShell);
  window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: file + "#tong" } }));
  return { ...view, set, undo };
}

// TC-UNIT-GUIDE-007
it("shows values from ParamMeta, applies them in one history step and offers undo", async () => {
  const { findByRole, container, set, undo } = openGuide(true);
  const button = await findByRole("button", { name: "Áp dụng" });
  await waitFor(() => expect(button.getAttribute("aria-disabled")).toBe("false"));
  const card = container.querySelector("[data-guide-recipe]")!;
  expect([...card.querySelectorAll("li")].map((li) => li.textContent)).toContain(`${t("edit.basic.exposure.label")} +0,30 EV`);
  expect(card.querySelectorAll("li")).toHaveLength(4);
  await fireEvent.click(button);
  await waitFor(() => expect(set).toHaveBeenCalledTimes(1));
  expect(set).toHaveBeenCalledWith("recipe-session", recipe.patch, `common.guide.recipe.${id}`, null);
  await fireEvent.click(await findByRole("button", { name: t("common.menu.edit.undo") }));
  await waitFor(() => expect(undo).toHaveBeenCalledWith("recipe-session"));
});

// TC-UNIT-GUIDE-007
it.each([
  ["no image", false, recipe, "common.guide.recipe_needs_image"],
  ["unknown path", true, { patch: { tone: { nope: 1 } } }, "common.guide.recipe_invalid"],
  ["other source kind", true, { ...recipe, sourceKinds: ["rgb"] }, "common.guide.recipe_invalid"],
] as const)("disables apply with a reason: %s", async (_name, hasImage, served, reason) => {
  const { findByRole, container, set } = openGuide(hasImage, served);
  const button = await findByRole("button", { name: "Áp dụng" });
  await waitFor(() => expect(button.getAttribute("title")).toBe(t(reason)));
  expect(button.getAttribute("aria-disabled")).toBe("true");
  expect(container.querySelector("[data-guide-recipe]")!.textContent).toContain("mô tả");
  await fireEvent.click(button);
  expect(set).not.toHaveBeenCalled();
});
