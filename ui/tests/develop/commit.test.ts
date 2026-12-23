import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ParamMeta } from "../../src/lib/ipc/bindings";
import { ipcError, mockInvoke } from "../../src/lib/ipc/mock";
import { ParamCommitter } from "../../src/lib/develop/params/commit";
import { DevelopParamStore } from "../../src/lib/develop/params/paramStore.svelte";
import rawJson from "../fixtures/param_catalog.raw.json";

const showIpcError = vi.hoisted(() => vi.fn());
vi.mock("../../src/lib/shell/hosts/showIpcError", () => ({ showIpcError }));

type Json = Record<string, unknown>;
type SetCall = { patch: Json; label: string | null; coalesceKey: string | null };
const EV = "/exposure/ev";

/** Core double: RFC 7396 merge, one History step per run of equal `coalesceKey`. */
function setup() {
  const core = {
    params: {} as Json,
    version: 1,
    calls: [] as SetCall[],
    resets: [] as Json[],
    history: [] as (string | null)[],
    /** Runs before a patch is applied; may throw or wait. */
    before: (() => undefined) as (call: number) => unknown,
  };
  const merge = (doc: Json, patch: Json): Json => {
    const out = { ...doc };
    for (const [k, v] of Object.entries(patch)) {
      if (v === null) delete out[k];
      else if (typeof v === "object" && !Array.isArray(v)) out[k] = merge((out[k] ?? {}) as Json, v as Json);
      else out[k] = v;
    }
    return out;
  };
  mockInvoke({
    dev_get_params: () => ({ params: core.params, paramsVersion: core.version, sourceKind: "raw" }),
    dev_set_params: async (a) => {
      const call = structuredClone(a) as unknown as SetCall;
      core.calls.push(call);
      await core.before(core.calls.length);
      core.params = merge(core.params, call.patch);
      if (call.coalesceKey === null || core.history.at(-1) !== call.coalesceKey) core.history.push(call.coalesceKey);
      return { paramsVersion: ++core.version };
    },
    dev_reset_params: (a) => {
      core.resets.push(a as Json);
      core.params = {};
      return { paramsVersion: ++core.version };
    },
  });
  const frames: Array<() => void> = [];
  const store = new DevelopParamStore("s1", rawJson as unknown as ParamMeta[]);
  const committer = new ParamCommitter(store, (cb) => frames.push(cb));
  /** One animation frame, then every reply that is ready. */
  const frame = async () => {
    frames.splice(0).forEach((cb) => cb());
    await new Promise((r) => setTimeout(r));
  };
  return { core, store, committer, frame };
}

beforeEach(() => showIpcError.mockClear());

describe("ParamCommitter", () => {
  // TC-UNIT-UI-002, TC-UNIT-DEVUI-004
  it("a 2 s drag sends at most one patch per frame, ends on the last value, makes one History step", async () => {
    const { core, store, committer, frame } = setup();
    const drag = committer.begin(EV);
    for (let i = 1; i <= 240; i++) {
      committer.push(EV, i / 100, drag);
      expect(store.get(EV)).toBe(i / 100); // shown at once
      if (i % 2 === 0) await frame();
    }
    await committer.end(drag);
    expect(core.calls.length).toBeLessThanOrEqual(120);
    expect(core.calls.at(-1)?.patch).toEqual({ exposure: { ev: 2.4 } });
    expect(new Set(core.calls.map((c) => c.coalesceKey))).toEqual(new Set([drag]));
    expect(drag).toMatch(/^\/exposure\/ev#.+/);
    expect(core.history).toHaveLength(1);

    const second = committer.begin(EV);
    committer.push(EV, 1, second);
    await committer.end(second);
    expect(core.history).toHaveLength(2);
  });

  // TC-UNIT-DEVUI-004
  it("end() sends the last value without waiting for a frame", async () => {
    const { core, committer, frame } = setup();
    const drag = committer.begin(EV);
    committer.push(EV, 0.7, drag);
    await committer.end(drag);
    expect(core.calls.map((c) => c.patch)).toEqual([{ exposure: { ev: 0.7 } }]);
    await frame();
    expect(core.calls).toHaveLength(1);
  });

  // TC-UNIT-UI-002
  it("never overlaps calls: a slow core gets only the newest value next", async () => {
    const { core, committer, frame } = setup();
    let reply = () => {};
    core.before = (n) => (n === 1 ? new Promise<void>((r) => (reply = r)) : undefined);
    const drag = committer.begin(EV);
    for (const v of [1, 2, 3]) {
      committer.push(EV, v, drag);
      await frame();
    }
    expect(core.calls).toHaveLength(1);
    reply();
    await committer.end(drag);
    expect(core.calls.map((c) => c.patch)).toEqual([{ exposure: { ev: 1 } }, { exposure: { ev: 3 } }]);
  });

  it("merges the paths of one drag, and keeps edits without a drag apart", async () => {
    const { core, store, committer, frame } = setup();
    const drag = committer.begin("/grading/shadows");
    committer.push("/grading/shadows", { h: 210, s: 40 }, drag);
    committer.push("/grading/shadows", { s: 41 }, drag);
    await committer.end(drag);
    expect(core.calls.map((c) => c.patch)).toEqual([{ grading: { shadows: { h: 210, s: 41 } } }]);
    expect(store.get("/grading/shadows/h")).toBe(210);

    committer.push(EV, 1);
    committer.push("/tone/shadows", 5);
    await frame();
    expect(core.calls.slice(1)).toMatchObject([
      { patch: { exposure: { ev: 1 } }, coalesceKey: null },
      { patch: { tone: { shadows: 5 } }, coalesceKey: null },
    ]);
  });

  // TC-UNIT-DEVUI-023
  it("a refused patch during a drag shows one toast and later values still go through", async () => {
    const { core, store, committer, frame } = setup();
    core.before = (n) => {
      if (n === 3 || n === 4) throw ipcError("E_INVALID_ARG", "common.error.invalid_arg");
    };
    const drag = committer.begin(EV);
    const shown: unknown[] = [];
    for (const v of [1, 2, 3, 4, 5]) {
      committer.push(EV, v, drag);
      await frame();
      shown.push(store.get(EV));
    }
    await committer.end(drag);
    expect(shown).toEqual([1, 2, 2, 2, 5]);
    expect(showIpcError).toHaveBeenCalledTimes(1);
    expect(showIpcError.mock.calls[0][0]).toMatchObject({ messageKey: "common.error.invalid_arg" });

    // The next drag reports its own error.
    core.before = () => {
      throw ipcError("E_INVALID_ARG", "common.error.invalid_arg");
    };
    const next = committer.begin(EV);
    committer.push(EV, 9, next);
    await committer.end(next);
    expect(store.get(EV)).toBe(5);
    expect(showIpcError).toHaveBeenCalledTimes(2);
  });

  // TC-UNIT-DEVUI-023
  it("a session closed mid-drag puts the confirmed value back and does not hang", async () => {
    const { store, committer, frame } = setup();
    const drag = committer.begin(EV);
    committer.push(EV, 1, drag);
    await frame();
    const closed = () => {
      throw ipcError("E_NOT_FOUND", "common.error.not_found");
    };
    mockInvoke({ dev_set_params: closed, dev_get_params: closed });
    committer.push(EV, 2, drag);
    await frame();
    committer.push(EV, 3, drag);
    await committer.end(drag);
    expect(store.get(EV)).toBe(1);
    expect(showIpcError).toHaveBeenCalledTimes(1);
  });

  it("reset('section') is one patch of nulls, reset('all') is dev_reset_params", async () => {
    const { core, store, committer } = setup();
    committer.push(EV, 1);
    committer.push("/hsl/red/s", 20);
    // Not in the catalog, still reset with its section.
    committer.push("/curve/rgb", [[0, 0], [1, 1]]);
    await committer.reset("section", ["exposure", "curve"]);
    expect(core.calls).toHaveLength(4);
    expect(core.calls.at(-1)).toMatchObject({
      patch: { exposure: null, curve: null },
      label: "reset",
      coalesceKey: null,
    });
    expect(store.get(EV)).toBe(0);
    expect(store.get("/curve/rgb")).toBeUndefined();
    expect(store.get("/hsl/red/s")).toBe(20);

    await committer.reset("all");
    expect(core.resets).toMatchObject([{ sessionId: "s1", scope: "all", path: null }]);
    expect(core.calls).toHaveLength(4);
  });
});
