import { describe, expect, it, vi } from "vitest";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import manifestJson from "../../src/lib/develop/catalog/manifest.develop.json";
import {
  checkCoverage,
  controlLevels,
  type PanelManifest,
} from "../../src/lib/develop/catalog/coverage";
import rawJson from "../fixtures/param_catalog.raw.json";
import rgbJson from "../fixtures/param_catalog.rgb.json";

const devParamCatalog = vi.fn();
vi.mock("../../src/lib/ipc/bindings", () => ({
  commands: { devParamCatalog: (...a: unknown[]) => devParamCatalog(...a) },
}));
const { loadDevelopCatalog } = await import("../../src/lib/develop/catalog/catalogStore.svelte");

const manifest = manifestJson as unknown as PanelManifest;
const catalogs = { raw: rawJson as unknown as ParamMeta[], rgb: rgbJson as unknown as ParamMeta[] };
const strict = process.env.DEVUI_COVERAGE_STRICT === "1";
const items = (m: PanelManifest) => m.panels.flatMap((p) => p.groups.flatMap((g) => g.items));

describe.each(["raw", "rgb"] as const)("coverage (%s)", (source) => {
  const catalog = catalogs[source];
  const base = checkCoverage(manifest, catalog, source);

  // TC-UNIT-DEVUI-001
  it("real manifest against the real catalog", () => {
    if (strict) expect(base).toEqual({ missing: [], extra: [], duplicate: [] });
    else if (base.missing.length + base.extra.length + base.duplicate.length > 0)
      console.warn(`develop coverage (${source})`, base);
    expect(base.duplicate).toEqual([]);
  });

  // TC-UNIT-DEVUI-001
  it("names a removed path, an unknown path and a repeated path", () => {
    const broken = structuredClone(manifest);
    const tone = broken.panels.find((p) => p.id === "edit.basic")!.groups.find((g) => g.id === "tone")!;
    tone.items = tone.items.filter((i) => !("path" in i && i.path === "/tone/shadows"));
    tone.items.push({ path: "/tone/nope" }, { path: "/exposure/ev" }, { path: "/look/skin_protect" });
    const report = checkCoverage(broken, catalog, source);
    expect(report.missing).toEqual([...base.missing, "/tone/shadows"]);
    expect(report.extra).toContain("/tone/nope");
    // Repeated inside the manifest, or also owned by another spec.
    expect(report.duplicate).toEqual(["/exposure/ev", "/look/skin_protect"]);
  });

  // TC-UNIT-TONE-010 (CHG-0076): guided/llf sit behind a Cargo flag no release enables, so no control.
  it("does not offer /tone/method", () => {
    expect(items(manifest).some((i) => "path" in i && i.path === "/tone/method")).toBe(false);
  });

  // TC-UNIT-DEVUI-002
  it("gives every control minLevel = tier", () => {
    const levels = controlLevels(manifest, catalog);
    const tier = new Map(catalog.map((m) => [m.path, m.tier]));
    for (const item of items(manifest)) {
      if ("path" in item && tier.has(item.path)) expect(levels.get(item.path)).toBe(tier.get(item.path));
    }
    expect(levels.get("/exposure/ev")).toBe("oneclick");
    expect(levels.get("/grading/shadows")).toBe("advanced");
    expect(levels.get("rotate_flip")).toBe("basic");
  });
});

describe("catalog store", () => {
  it("fetches once per apiVersion and source kind, and retries after a failure", async () => {
    devParamCatalog.mockResolvedValueOnce({ status: "error", error: { code: "E_NOT_FOUND" } });
    devParamCatalog.mockResolvedValue({ status: "ok", data: catalogs.raw });
    await expect(loadDevelopCatalog("s1", "raw", "0.9.0")).rejects.toBeDefined();
    await loadDevelopCatalog("s1", "raw", "0.9.0");
    await loadDevelopCatalog("s2", "raw", "0.9.0");
    expect(devParamCatalog).toHaveBeenCalledTimes(2);
    await loadDevelopCatalog("s3", "rgb", "0.9.0");
    await loadDevelopCatalog("s4", "raw", "0.10.0");
    expect(devParamCatalog).toHaveBeenCalledTimes(4);
  });
});
