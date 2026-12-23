import { describe, expect, it } from "vitest";
import { get } from "svelte/store";
import { createParamStore } from "./store";

// TC-UNIT-PARAM-006 (paramsVersion store): stale snapshots never overwrite newer ones.
describe("createParamStore", () => {
  it("keeps the newest paramsVersion and drops stale snapshots", () => {
    const store = createParamStore("s1");
    expect(store.apply(2, { exposure: { ev: 0.5 } })).toBe(true);
    expect(store.apply(1, { exposure: { ev: 9 } })).toBe(false);
    expect(store.apply(2, { exposure: { ev: 9 } })).toBe(false);
    const state = get(store);
    expect(state?.paramsVersion).toBe(2);
    expect(state?.params).toEqual({ exposure: { ev: 0.5 } });
  });
});
