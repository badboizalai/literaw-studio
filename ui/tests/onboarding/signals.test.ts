// TC-UNIT-ONB-008
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { flushSync } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import { compareStore } from "../../src/lib/canvas/compare/compareStore.svelte";
import { openSample } from "../../src/lib/onboarding/samples";
import { watchTourSignals } from "../../src/lib/onboarding/signals.svelte";

afterEach(clearMocks);

it("opens the copied sample through the existing library IPC and rejects folders", async () => {
  const invoke = vi.fn((command): { path: string } | { imageId: string | null } => command === "samples_open" ? { path: "/samples/test.raw" } : { imageId: "sample" });
  mockIPC(invoke);
  expect(await openSample("portrait")).toBe("sample");
  expect(invoke).toHaveBeenNthCalledWith(1, "samples_open", { id: "portrait" });
  expect(invoke).toHaveBeenNthCalledWith(2, "lib_open_path", { path: "/samples/test.raw" });
  invoke.mockReturnValueOnce({ path: "/samples/test.raw" }).mockReturnValueOnce({ imageId: null });
  await expect(openSample("portrait")).rejects.toThrow();
});

it("adapts live signals and removes its listeners on teardown", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  const signal = vi.fn();
  const dragging = vi.fn();
  const { stop, watchImage } = watchTourSignals(signal, dragging);
  watchImage("sample");
  try {
    flushSync();
    window.dispatchEvent(new Event("pointerdown"));
    await emit("dev://params-changed", { source: "auto" });
    window.dispatchEvent(new Event("pointercancel"));
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail: { anchor: "guide", sourceKey: "edit.basic.auto" } }));
    compareStore.set("other", { peek: true });
    flushSync();
    compareStore.set("sample", { peek: true });
    flushSync();
    compareStore.set("sample", { divider: 0.6 });
    flushSync();
    await emit("job://progress", { jobId: "unrelated", kind: "other" });
    await emit("job://done", { jobId: "unrelated" });
    await emit("job://progress", { jobId: "export", kind: "export.batch" });
    await emit("job://done", { jobId: "export" });
    await emit("job://done", { jobId: "export" });
    expect(dragging.mock.calls).toEqual([[true], [false]]);
    expect(signal.mock.calls.map(([{ event }]) => event)).toEqual([
      "dev://params-changed", "help:open-guide", "compare:peek", "export:done",
    ]);
    expect(signal.mock.calls[0]?.[0].payload).toMatchObject({ source: "auto" });
  } finally {
    stop();
  }
  flushSync();
  await emit("dev://params-changed", { source: "auto" });
  window.dispatchEvent(new Event("pointerdown"));
  expect(signal).toHaveBeenCalledTimes(4);
  expect(dragging).toHaveBeenCalledTimes(2);
});
