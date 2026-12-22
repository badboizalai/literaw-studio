import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createHelpController, type HelpController } from "./controller";
import { applyTooltipSettings } from "./settings-binding";

let c: HelpController;
const ms = (n: number) => vi.advanceTimersByTime(n);

beforeEach(() => {
  vi.useFakeTimers();
  c = createHelpController();
});
afterEach(() => vi.useRealTimers());

describe("TC-UNIT-TIP-009 settings binding", () => {
  // TC-UNIT-TIP-009
  it("TC-UNIT-TIP-009 mode off from settings applies at once: hover silent, F1 still shows L2", () => {
    applyTooltipSettings(c, { tooltip: { mode: "off", delay_ms: 400 } });
    c.pointerEnter("a");
    ms(2000);
    expect(c.state.phase).toBe("idle");
    c.focus("a");
    c.keyDown("F1");
    expect(c.state.phase).toBe("l2");
  });

  // TC-UNIT-TIP-009
  it("TC-UNIT-TIP-009 switching on to off while pending hides the tooltip", () => {
    applyTooltipSettings(c, { tooltip: { mode: "on", delay_ms: 400 } });
    c.pointerEnter("a");
    expect(c.state.phase).toBe("pending1");
    applyTooltipSettings(c, { tooltip: { mode: "off", delay_ms: 400 } });
    expect(c.state.phase).toBe("idle");
  });

  // TC-UNIT-TIP-009
  it("TC-UNIT-TIP-009 delay from settings is used for the next hover", () => {
    applyTooltipSettings(c, { tooltip: { mode: "on", delay_ms: 1000 } });
    c.pointerEnter("a");
    ms(999);
    expect(c.state.phase).toBe("pending1");
    ms(1);
    expect(c.state.phase).toBe("l1");
  });

  // TC-UNIT-TIP-009
  it("TC-UNIT-TIP-009 shift mode from settings: hover alone shows nothing", () => {
    applyTooltipSettings(c, { tooltip: { mode: "shift", delay_ms: 400 } });
    c.pointerEnter("a");
    ms(2000);
    expect(c.state.phase).toBe("idle");
  });
});
