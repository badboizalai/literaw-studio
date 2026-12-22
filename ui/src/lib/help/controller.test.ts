import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createHelpController, type HelpController } from "./controller";

let c: HelpController;
const ms = (n: number) => vi.advanceTimersByTime(n);

beforeEach(() => {
  vi.useFakeTimers();
  c = createHelpController();
});
afterEach(() => vi.useRealTimers());

describe("TC-UNIT-TIP-003 delay / warm-up / long timer", () => {
  it("TC-UNIT-TIP-003 shows L1 after 400 ms hover, hides on leave", () => {
    c.pointerEnter("a");
    ms(399);
    expect(c.state.phase).toBe("pending1");
    ms(1);
    expect(c.state).toEqual({ phase: "l1", key: "a" });
    c.pointerLeave("a");
    expect(c.state.phase).toBe("idle");
  });

  it("TC-UNIT-TIP-003 keyboard focus shows L1 after 400 ms; Esc closes", () => {
    c.focus("a");
    ms(400);
    expect(c.state.phase).toBe("l1");
    c.keyDown("Escape");
    expect(c.state.phase).toBe("idle");
  });

  it("TC-UNIT-TIP-003 warm-up: neighbour within 600 ms shows instantly, later waits", () => {
    c.pointerEnter("a");
    ms(400);
    c.pointerLeave("a");
    ms(600);
    c.pointerEnter("b");
    expect(c.state).toEqual({ phase: "l1", key: "b" });
    c.pointerLeave("b");
    ms(601);
    c.pointerEnter("a");
    expect(c.state.phase).toBe("pending1");
  });

  it("TC-UNIT-TIP-003 L2 after +1200 ms, Shift, F1 or ? icon", () => {
    c.pointerEnter("a");
    ms(400);
    ms(1199);
    expect(c.state.phase).toBe("l1");
    ms(1);
    expect(c.state.phase).toBe("l2");
    c.close();
    c.pointerEnter("a");
    ms(400);
    c.keyDown("Shift");
    expect(c.state.phase).toBe("l2");
    c.close();
    c.focus("b");
    c.keyDown("F1");
    expect(c.state).toEqual({ phase: "l2", key: "b" });
    c.close();
    c.iconClick("c");
    expect(c.state).toEqual({ phase: "l2", key: "c" });
  });

  it("TC-UNIT-TIP-003 custom delay and touch long-press 500 ms", () => {
    c.setDelay(0);
    c.pointerEnter("a");
    expect(c.state.phase).toBe("l1");
    c.close();
    c.setDelay(400);
    c.pressStart("t");
    ms(499);
    expect(c.state.phase).toBe("idle");
    ms(1);
    expect(c.state).toEqual({ phase: "l1", key: "t" });
    c.close();
    c.pressStart("t");
    ms(300);
    c.pressEnd();
    ms(500);
    expect(c.state.phase).toBe("idle");
  });
});

describe("TC-UNIT-TIP-008 suppression / singleton / bridge", () => {
  it("TC-UNIT-TIP-008 no tooltip while dragging or menu open; drag start closes", () => {
    c.pointerEnter("a");
    ms(400);
    c.setDragging(true);
    expect(c.state.phase).toBe("idle");
    c.pointerEnter("b");
    ms(2000);
    expect(c.state.phase).toBe("idle");
    c.setDragging(false);
    c.setMenuOpen(true);
    c.pointerEnter("b");
    ms(2000);
    expect(c.state.phase).toBe("idle");
  });

  it("TC-UNIT-TIP-008 singleton: new key replaces old", () => {
    c.pointerEnter("a");
    ms(400);
    c.pointerEnter("b");
    expect(c.state.key).toBe("b");
    ms(400);
    expect(c.state).toEqual({ phase: "l1", key: "b" });
  });

  it("TC-UNIT-TIP-008 L2 stays when pointer moves into tooltip; closes when both left; Esc closes", () => {
    c.pointerEnter("a");
    c.keyDown("Shift");
    c.pointerLeave("a");
    c.tooltipEnter();
    ms(1000);
    expect(c.state.phase).toBe("l2");
    c.tooltipLeave();
    ms(200);
    expect(c.state.phase).toBe("idle");
    c.pointerEnter("a");
    c.keyDown("Shift");
    c.keyDown("Escape");
    expect(c.state.phase).toBe("idle");
  });

  it("TC-UNIT-TIP-008 guide click emits help:open-guide key and closes", () => {
    const open = vi.fn();
    c = createHelpController({ onOpenGuide: open });
    c.iconClick("a");
    c.openGuide();
    expect(open).toHaveBeenCalledWith("a");
    expect(c.state.phase).toBe("idle");
  });
});

describe("TC-UNIT-TIP-009 modes", () => {
  it("TC-UNIT-TIP-009 off: hover never shows, F1 and icon still show L2", () => {
    c.setMode("off");
    c.pointerEnter("a");
    ms(2000);
    expect(c.state.phase).toBe("idle");
    c.focus("a");
    c.keyDown("F1");
    expect(c.state.phase).toBe("l2");
  });

  it("TC-UNIT-TIP-009 shift: hover alone shows nothing, Shift shows L1, again L2", () => {
    c.setMode("shift");
    c.pointerEnter("a");
    ms(2000);
    expect(c.state.phase).toBe("idle");
    c.keyDown("Shift");
    expect(c.state.phase).toBe("l1");
    c.keyDown("Shift");
    expect(c.state.phase).toBe("l2");
  });

  it("TC-UNIT-TIP-009 switching to off applies immediately", () => {
    c.pointerEnter("a");
    ms(400);
    c.setMode("off");
    expect(c.state.phase).toBe("idle");
  });
});

// TC-UNIT-HELP-008
describe("TC-UNIT-HELP-008 F1 again on L2 opens the guide", () => {
  it("F1 while L2 is showing emits once and closes", () => {
    const open = vi.fn();
    c = createHelpController({ onOpenGuide: open });
    c.focus("a");
    c.keyDown("F1");
    expect(c.state).toEqual({ phase: "l2", key: "a" });
    c.keyDown("F1");
    expect(open).toHaveBeenCalledTimes(1);
    expect(open).toHaveBeenCalledWith("a");
    expect(c.state.phase).toBe("idle");
  });

  it("F1 outside L2 keeps F05 behaviour: goes to L2, never the guide", () => {
    const open = vi.fn();
    c = createHelpController({ onOpenGuide: open });
    c.focus("a");
    ms(400); // pending1 → L1
    c.keyDown("F1");
    expect(c.state).toEqual({ phase: "l2", key: "a" });
    c.close();
    c.pointerEnter("b");
    ms(400); // L1
    c.keyDown("F1");
    expect(c.state).toEqual({ phase: "l2", key: "b" });
    expect(open).not.toHaveBeenCalled();
  });
});
