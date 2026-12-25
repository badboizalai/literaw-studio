import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, expect, it, vi } from "vitest";
import { initI18n } from "../../i18n";
import { commands, events, type AnalyzeFacesSummary, type FaceSummaryDto } from "../../ipc/bindings";
import { createShortcutRegistry } from "../../shell/registry/shortcuts";
import FacePicker, { landmarkShortcut } from "./FacePicker.svelte";

vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

afterEach(() => {
  cleanup();
  initI18n("vi");
  vi.restoreAllMocks();
});

const face: FaceSummaryDto = {
  faceId: "f000000000000001",
  bbox: { x: 0.1, y: 0.2, w: 0.3, h: 0.4 },
  confidence: 0.9,
  landmarksCount: 478,
  sizeClass: "large",
  quality: { tooSmall: false, profile: false, occludedPartial: false, lowLight: false, cutByFrame: false },
};

const summary = (faces: FaceSummaryDto[]): AnalyzeFacesSummary => ({
  faces, rejectedCount: 0, fromCache: true, ms: null,
});

// TC-E2E-FACE-001
it("puts labeled native face buttons in Tab order and exposes selection", async () => {
  const second = { ...face, faceId: "f000000000000002" };
  vi.spyOn(commands, "retAnalyzeFaces").mockResolvedValue({ status: "ok", data: summary([face, second]) });
  const select = vi.fn();
  const { container } = render(FacePicker, { props: { sessionId: "s1", onselect: select } });
  await fireEvent.click(screen.getByRole("button", { name: "Phân tích khuôn mặt" }));

  const first = await screen.findByRole("button", { name: "Khuôn mặt 1 trên 2" });
  const next = screen.getByRole("button", { name: "Khuôn mặt 2 trên 2" });
  expect(first.compareDocumentPosition(next) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  for (const frame of [first, next]) {
    expect(frame).toBeInstanceOf(HTMLButtonElement);
    expect(frame.tabIndex).toBe(0);
    frame.focus();
    expect(document.activeElement).toBe(frame);
  }
  // jsdom does not perform native Enter activation, so exercise the button's click separately.
  await fireEvent.click(next);
  expect(first.getAttribute("aria-pressed")).toBe("false");
  expect(next.getAttribute("aria-pressed")).toBe("true");
  expect(select).toHaveBeenLastCalledWith(second.faceId);
  const { violations } = await axe.run(container, {
    runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
    rules: { "color-contrast": { enabled: false } },
  });
  expect(violations.map((violation) => violation.id)).toEqual([]);
});

// TC-E2E-FACE-001
it("uses group mode and shows a localized no-face result when a fast job finishes", async () => {
  initI18n("en");
  let finish: Parameters<typeof events.jobDone.listen>[0] | undefined;
  vi.spyOn(events.jobDone, "listen").mockImplementation(async (handler) => {
    finish = handler;
    return () => {};
  });
  const analyze = vi.spyOn(commands, "retAnalyzeFaces").mockImplementation(async () => {
    await finish?.({ event: "job://done", id: 0, payload: { jobId: "j_other", summary: summary([face]) } });
    await finish?.({ event: "job://done", id: 0, payload: { jobId: "j_1", summary: summary([]) } });
    return { status: "ok", data: { jobId: "j_1" } };
  });
  render(FacePicker, { props: { sessionId: "s1" } });
  await fireEvent.click(screen.getByRole("checkbox", { name: "Group photo" }));
  await fireEvent.click(screen.getByRole("button", { name: "Analyse faces" }));

  await screen.findByText(/no face found/i);
  expect(analyze).toHaveBeenCalledWith("s1", true);
  initI18n("vi");
  await screen.findByText(/không tìm thấy khuôn mặt/i);
});

// TC-E2E-FACE-001
it("dispatches Shift+L only in Retouch, outside a text input", () => {
  const toggle = vi.fn();
  const registry = createShortcutRegistry(String);
  registry.register(landmarkShortcut(() => ({ toggleOverlay: toggle })));
  const key = new KeyboardEvent("keydown", { code: "KeyL", shiftKey: true, cancelable: true });
  expect(registry.dispatch(key, { module: "edit", inTextInput: false, composing: false })).toBe(false);
  expect(registry.dispatch(key, { module: "retouch", inTextInput: true, composing: false })).toBe(false);
  expect(registry.dispatch(key, { module: "retouch", inTextInput: false, composing: false })).toBe(true);
  expect(toggle).toHaveBeenCalledTimes(1);
});
