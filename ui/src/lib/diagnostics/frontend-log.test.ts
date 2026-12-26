import { beforeEach, describe, expect, it, vi } from "vitest";

const { appLogFrontend } = vi.hoisted(() => ({
  appLogFrontend: vi.fn<(...a: unknown[]) => Promise<void>>(() => Promise.resolve()),
}));
vi.mock("../ipc/bindings", () => ({ commands: { appLogFrontend } }));

import { ports } from "../i18n";
import { installFrontendLog } from "./frontend-log";

// TC-UNIT-LOG-006 (UI side): JS errors, rejections and i18n warnings reach app_log_frontend.
describe("frontend-log", () => {
  const target = new EventTarget();
  installFrontendLog(target);
  beforeEach(() => appLogFrontend.mockClear());

  it("forwards window errors with the stack, cut to 4 KB", () => {
    const error = new Error("boom");
    target.dispatchEvent(Object.assign(new Event("error"), { message: "m".repeat(9000), error }));
    const [level, message, stack] = appLogFrontend.mock.calls[0] as string[];
    expect(level).toBe("error");
    expect(message).toHaveLength(4096);
    expect(stack).toContain("boom");
  });

  it("forwards unhandled rejections, Error or not", () => {
    target.dispatchEvent(Object.assign(new Event("unhandledrejection"), { reason: "nope" }));
    expect(appLogFrontend).toHaveBeenCalledWith("error", "nope", null);
  });

  it("forwards missing i18n keys as warnings", () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    ports.report("a.b", "vi");
    expect(appLogFrontend).toHaveBeenCalledWith("warn", "i18n: missing key a.b (vi)", null);
  });

  it("swallows a failing command so it cannot feed back into unhandledrejection", async () => {
    appLogFrontend.mockReturnValueOnce(Promise.reject(new Error("denied")));
    target.dispatchEvent(Object.assign(new Event("unhandledrejection"), { reason: "x" }));
    await Promise.resolve();
    expect(appLogFrontend).toHaveBeenCalledTimes(1);
  });
});
