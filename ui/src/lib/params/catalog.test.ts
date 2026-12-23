import { beforeEach, describe, expect, it, vi } from "vitest";

const devParamCatalog = vi.fn();
vi.mock("../ipc/bindings", () => ({ commands: { devParamCatalog: (...a: unknown[]) => devParamCatalog(...a) } }));

const { loadCatalog, findParam } = await import("./catalog");

const ev = { path: "/exposure/ev", min: -5, max: 5, step: 0.01, unit: "EV", i18n: "edit.basic.exposure" };
const ok = (data: unknown) => ({ status: "ok", data });

// TC-UNIT-PARAM-006 (catalog fetch): fetched once per session; a failed fetch is retried.
describe("loadCatalog", () => {
  beforeEach(() => devParamCatalog.mockReset());

  it("memoises per session and finds the exposure slider", async () => {
    devParamCatalog.mockResolvedValue(ok([ev]));
    const a = await loadCatalog("s-memo");
    await loadCatalog("s-memo");
    expect(devParamCatalog).toHaveBeenCalledTimes(1);
    expect(findParam(a, "/exposure/ev")).toMatchObject({ min: -5, max: 5, step: 0.01, unit: "EV" });
  });

  it("retries after a failed fetch", async () => {
    devParamCatalog.mockResolvedValueOnce({ status: "error", error: { code: "E_NOT_FOUND" } });
    devParamCatalog.mockResolvedValueOnce(ok([ev]));
    await expect(loadCatalog("s-retry")).rejects.toBeDefined();
    await expect(loadCatalog("s-retry")).resolves.toHaveLength(1);
    expect(devParamCatalog).toHaveBeenCalledTimes(2);
  });
});
