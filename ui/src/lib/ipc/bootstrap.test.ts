import { describe, expect, it } from "vitest";
import { bootstrap } from "./bootstrap";
import { UI_API_VERSION, VersionGate } from "./client";
import { mockInvoke } from "./mock";

const state = {
  openSessions: [{ sessionId: "s1", imageId: "img1", paramsVersion: 20 }],
  runningJobs: [],
  safeMode: false,
};

function core(apiVersion: string) {
  const calls: string[] = [];
  mockInvoke({
    app_get_info: () => (calls.push("app_get_info"), { apiVersion }),
    app_get_state: () => (calls.push("app_get_state"), state),
  });
  return calls;
}

describe("bootstrap", () => {
  // TC-INT-IPC-011
  it("blocks on an incompatible core and calls nothing else", async () => {
    const calls = core("1.4.0");
    await expect(bootstrap(new VersionGate())).rejects.toMatchObject({
      ipc: {
        code: "E_API_VERSION",
        messageKey: "common.error.api_version",
        severity: "fatal",
        params: { uiVersion: UI_API_VERSION, coreVersion: "1.4.0" },
      },
    });
    expect(calls).toEqual(["app_get_info"]);
  });

  it("requires the IPC minor that exposes feature metrics", async () => {
    const calls = core("0.55.0");
    await expect(bootstrap(new VersionGate())).rejects.toMatchObject({
      ipc: { code: "E_API_VERSION" },
    });
    expect(calls).toEqual(["app_get_info"]);
  });

  it("requires the IPC minor that exposes liquify brush and overlay commands", async () => {
    const calls = core("0.56.0");
    await expect(bootstrap(new VersionGate())).rejects.toMatchObject({
      ipc: { code: "E_API_VERSION" },
    });
    expect(calls).toEqual(["app_get_info"]);
  });

  it("requires the IPC minor that exposes R03 skinTone and toneNotices", async () => {
    const calls = core("0.61.0");
    await expect(bootstrap(new VersionGate())).rejects.toMatchObject({
      ipc: { code: "E_API_VERSION" },
    });
    expect(calls).toEqual(["app_get_info"]);
  });

  // TC-INT-IPC-010 (UI half): a reload resyncs sessions and their paramsVersion.
  it("resyncs open sessions on every load", async () => {
    core(UI_API_VERSION.replace(/\.\d+$/, ".3"));
    for (let load = 0; load < 2; load++) {
      const gate = new VersionGate();
      expect((await bootstrap(gate)).state).toEqual(state);
      expect(gate.accept("s1", 19)).toBe(false);
      expect(gate.accept("s1", 20)).toBe(true);
    }
  });
});
