// T-P13-17 — model-based undo/redo: a UI store fed only by wire events and command responses
// must match the core after every step. The core here is a mock behind `mockInvoke`; the real
// one is driven by crates/literaw-app/tests/history_ipc.rs.
// shortcut: the store lives in this test because ui/src has no edit store yet; point the test
// at the production store when it lands.
import { afterEach, describe, expect, it } from "vitest";
import {
  commands,
  type DevHistoryChanged,
  type DevParamsChanged,
} from "../../src/lib/ipc/bindings";
import { unwrap, VersionGate } from "../../src/lib/ipc/client";
import { mockInvoke } from "../../src/lib/ipc/mock";

type Params = Record<string, number>;
const SID = "s1";

/** Reference core: `states[head]` is current, `states.length - 1` entries are recorded. */
function mockCore() {
  const states: Params[] = [{}];
  let head = 0;
  let version = 0;
  const history: DevHistoryChanged[] = [];
  const params: DevParamsChanged[] = [];
  const snapshot = () => ({
    params: states[head],
    head,
    count: states.length - 1,
    canUndo: head > 0,
    canRedo: head < states.length - 1,
  });
  const emit = (source: DevParamsChanged["source"]) => {
    version += 1;
    params.push({ sessionId: SID, version, source });
    const { count, canUndo, canRedo } = snapshot();
    history.push({ sessionId: SID, head, count, canUndo, canRedo });
  };
  const record = (next: Params, source: DevParamsChanged["source"]) => {
    if (JSON.stringify(next) !== JSON.stringify(states[head])) {
      states.splice(head + 1, Infinity, next);
      head += 1;
      emit(source);
    }
    return { version };
  };
  const goto = (index: number, source: DevParamsChanged["source"]) => {
    if (index !== head && index >= 0 && index < states.length) {
      head = index;
      emit(source);
    }
    return { version, paramsVersion: version, labelKey: null };
  };
  mockInvoke({
    dev_get_params: () => ({ params: { ...states[head] }, version }),
    dev_set_params: (a) => record({ ...states[head], ...(a?.patch as Params) }, "ui"),
    dev_reset_params: () => record({}, "reset"),
    dev_undo: () => goto(head - 1, "undo"),
    dev_redo: () => goto(head + 1, "redo"),
    dev_history_goto: (a) => goto(a?.index as number, "undo"),
  });
  return { history, params, snapshot };
}

function uiStore() {
  const gate = new VersionGate();
  let seen = 0;
  const state = { params: {} as unknown, head: 0, count: 0, canUndo: false, canRedo: false };
  return {
    state,
    onHistory({ head, count, canUndo, canRedo }: DevHistoryChanged) {
      Object.assign(state, { head, count, canUndo, canRedo });
    },
    async onParams(e: DevParamsChanged) {
      // The gate lets equal versions through; `seen` skips the redundant refetch.
      if (!gate.accept(e.sessionId, e.version) || e.version === seen) return;
      seen = e.version;
      state.params = (await unwrap(commands.devGetParams(e.sessionId))).params;
    },
  };
}

/** Deterministic PRNG (mulberry32) so a failure reproduces from its seed. */
function rng(seed: number) {
  return (n: number) => {
    let t = (seed = (seed + 0x6d2b79f5) | 0);
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) % n;
  };
}

describe("TC-UNIT-UI-004 history store stays in sync with core over mock IPC", () => {
  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  // TC-INT-IPC-012 (UI half), TC-UNIT-UI-004
  it.each([1, 2, 3, 4])("500 random ops, seed %i", async (seed) => {
    const rand = rng(seed);
    const core = mockCore();
    const ui = uiStore();
    for (let step = 0; step < 500; step++) {
      const kind = rand(10);
      if (kind < 4) {
        const key = ["vibrance", "saturation", "exposure"][rand(3)];
        await unwrap(commands.devSetParams(SID, { [key]: rand(5) - 2 }, null, String(step)));
      } else if (kind === 4) await unwrap(commands.devResetParams(SID, "all", null));
      else if (kind < 7) await unwrap(commands.devUndo(SID));
      else if (kind < 9) await unwrap(commands.devRedo(SID));
      else await unwrap(commands.devHistoryGoto(SID, rand(core.snapshot().count + 1)));

      for (const e of core.history.splice(0)) ui.onHistory(e);
      for (const e of core.params.splice(0)) {
        await ui.onParams(e);
        // A late event for an older version must be dropped.
        await ui.onParams({ ...e, version: e.version - 1 });
      }
      expect(ui.state, `step ${step}`).toEqual(core.snapshot());
    }
  });
});
