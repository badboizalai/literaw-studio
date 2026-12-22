import { describe, expect, it } from "vitest";
import { commands } from "./bindings";
import { LiteRawError, VersionGate, apiCompatible, normalizeError, throttleLatest, unwrap } from "./client";
import { ipcError, mockInvoke } from "./mock";

// TC-UNIT-UI-002
describe("throttleLatest", () => {
  it("1000 calls over 120 frames send <= frames and the last value", () => {
    const frames: Array<() => void> = [];
    const sent: number[] = [];
    const f = throttleLatest((v: number) => sent.push(v), (cb) => frames.push(cb));
    for (let frame = 0; frame < 120; frame++) {
      for (let i = 0; i < 8; i++) f(frame * 8 + i);
      frames.splice(0).forEach((cb) => cb());
    }
    f(999_999);
    frames.splice(0).forEach((cb) => cb());
    expect(sent.length).toBeLessThanOrEqual(121);
    expect(sent.at(-1)).toBe(999_999);
  });
});

// TC-UNIT-UI-004, TC-UNIT-IPC-005
describe("VersionGate", () => {
  it("drops older versions, accepts newer, per session", () => {
    const g = new VersionGate();
    g.reset("s", 10);
    expect(g.accept("s", 9)).toBe(false);
    expect(g.accept("s", 11)).toBe(true);
    expect(g.accept("s", 10)).toBe(false);
    expect(g.accept("other", 1)).toBe(true);
  });
});

describe("unwrap / normalizeError", () => {
  it("maps a plain string from Tauri to E_INVALID_ARG", async () => {
    mockInvoke({ app_ping: () => { throw "invalid args `x`"; } });
    const err = await unwrap(commands.appPing()).catch((e) => e);
    expect(err).toBeInstanceOf(LiteRawError);
    expect(err.code).toBe("E_INVALID_ARG");
  });
  it("passes structured errors and ok data", async () => {
    mockInvoke({ app_ping: () => { throw ipcError("E_DECODE_CORRUPT", "common.error.decode_corrupt"); } });
    const err = await unwrap(commands.appPing()).catch((e) => e);
    expect(err.toMessage((k: string) => `T:${k}`)).toBe("T:common.error.decode_corrupt");
    mockInvoke({ app_ping: () => "pong" });
    expect(await unwrap(commands.appPing())).toBe("pong");
  });
  it("keeps IpcError identity", () => {
    const e = ipcError("E_UNKNOWN", "k");
    expect(normalizeError(e)).toBe(e);
  });
});

describe("apiCompatible", () => {
  it("pre-1.0 compares minor, post-1.0 major", () => {
    expect(apiCompatible("0.1.5", "0.1.0")).toBe(true);
    expect(apiCompatible("0.2.0", "0.1.0")).toBe(false);
    expect(apiCompatible("1.4.0", "2.0.0")).toBe(false);
    expect(apiCompatible("1.4.0", "1.0.0")).toBe(true);
  });
});
