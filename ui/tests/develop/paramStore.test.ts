import { flushSync } from "svelte";
import { toStore } from "svelte/store";
import { describe, expect, it } from "vitest";
import type { ChangeSource, ParamMeta } from "../../src/lib/ipc/bindings";
import { mockInvoke } from "../../src/lib/ipc/mock";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import rawJson from "../fixtures/param_catalog.raw.json";

type Json = Record<string, Record<string, unknown>>;
const catalog = rawJson as unknown as ParamMeta[];
const EV = "/exposure/ev";

function setup() {
  const core = { params: {} as Json, version: 1, gets: 0, sets: 0, hold: undefined as Promise<void> | undefined };
  mockInvoke({
    dev_get_params: async () => {
      core.gets++;
      const reply = { params: core.params, paramsVersion: core.version, sourceKind: "raw" };
      await core.hold;
      return reply;
    },
    dev_set_params: () => {
      core.sets++;
      return { paramsVersion: ++core.version };
    },
  });
  const store = new DevelopParamStore("s1", catalog);
  const change = (params: Json, source: ChangeSource) => {
    core.params = params;
    return { sessionId: "s1", version: ++core.version, source };
  };
  return { core, store, change };
}
const settled = () => new Promise((r) => setTimeout(r));

describe("DevelopParamStore", () => {
  // TC-UNIT-DEVUI-021
  it("an undo of 30 fields re-runs only those controls, in one flush, and sends no patch", async () => {
    const { core, store, change } = setup();
    await store.load();
    // ~120 controls: every catalog leaf, some shown twice.
    const paths = [...catalog, ...catalog].slice(0, 120).map((m) => m.path);
    const shown: unknown[] = [];
    let runs = 0;
    const stops = paths.map((p, i) =>
      toStore(() => store.get(p)).subscribe((v) => {
        runs++;
        shown[i] = v;
      }),
    );
    flushSync();
    expect(runs).toBe(120);

    const changed = catalog.filter((m) => typeof m.default === "number").slice(0, 30);
    const params: Json = {};
    for (const m of changed) {
      const keys = m.path.split("/").slice(1);
      const leaf = keys.pop() as string;
      let node = params as Record<string, unknown>;
      for (const k of keys) node = (node[k] ??= {}) as Record<string, unknown>;
      node[leaf] = (m.default as number) + 1;
    }
    runs = 0;
    await store.onParamsChanged(change(params, "undo"));
    flushSync();
    const hit = new Set(changed.map((m) => m.path));
    expect(runs).toBe(paths.filter((p) => hit.has(p)).length);
    paths.forEach((p, i) => {
      const def = catalog.find((m) => m.path === p)?.default;
      expect(shown[i], p).toEqual(hit.has(p) ? (def as number) + 1 : def);
    });
    expect(core.sets).toBe(0);
    stops.forEach((stop) => stop());
  });

  it("returns to the default when a field leaves the sparse params", async () => {
    const { store, change } = setup();
    await store.onParamsChanged(change({ exposure: { ev: 2 }, curve: { rgb: [[0, 0]] } }, "preset"));
    expect(store.get(EV)).toBe(2);
    expect(store.get("/curve/rgb")).toEqual([[0, 0]]);
    await store.onParamsChanged(change({}, "undo"));
    expect(store.get(EV)).toBe(0);
    expect(store.get("/curve/rgb")).toBeUndefined();
  });

  it("ignores its own 'ui' echo, before and after the reply, but follows a foreign 'ui' change", async () => {
    const { core, store, change } = setup();
    const own = new Map<string, unknown>([[EV, 1]]);
    store.edit(own);
    await store.onParamsChanged({ sessionId: "s1", version: 2, source: "ui" }); // echo first
    store.ack(own, 2);
    await store.onParamsChanged({ sessionId: "s1", version: 2, source: "ui" }); // echo again
    await store.onParamsChanged({ sessionId: "other", version: 9, source: "undo" });
    await settled();
    expect(core.gets).toBe(0);
    expect(store.get(EV)).toBe(1);

    core.version = 2;
    await store.onParamsChanged(change({ exposure: { ev: 1 }, geometry: { rotate: 90 } }, "ui"));
    expect(core.gets).toBe(1);
    expect(store.get("/geometry/rotate")).toBe(90);
  });

  it("fetches a foreign 'ui' change that arrived while an edit was in flight", async () => {
    const { core, store } = setup();
    const own = new Map<string, unknown>([[EV, 1]]);
    store.edit(own);
    core.params = { exposure: { ev: 1 }, tone: { shadows: 7 } };
    core.version = 3;
    await store.onParamsChanged({ sessionId: "s1", version: 3, source: "ui" });
    expect(core.gets).toBe(0);
    store.ack(own, 2);
    await settled();
    expect(store.get("/tone/shadows")).toBe(7);
  });

  it("a snapshot does not overwrite an unanswered edit, nor one confirmed after it was taken", async () => {
    const { core, store, change } = setup();
    let release = () => {};
    core.hold = new Promise((r) => (release = r));
    const own = new Map<string, unknown>([[EV, 1]]);
    const undo = store.onParamsChanged(change({ tone: { shadows: 3 } }, "undo")); // snapshot v2, reply held
    store.edit(own);
    core.params = { exposure: { ev: 1 }, tone: { shadows: 3 } };
    store.ack(own, ++core.version);
    release();
    await undo;
    expect(store.get(EV)).toBe(1);
    expect(store.get("/tone/shadows")).toBe(3);

    store.edit(new Map<string, unknown>([[EV, 4]]));
    await store.onParamsChanged(change({ tone: { shadows: 8 } }, "undo"));
    expect(store.get(EV)).toBe(4);
    expect(store.get("/tone/shadows")).toBe(8);
  });
});
