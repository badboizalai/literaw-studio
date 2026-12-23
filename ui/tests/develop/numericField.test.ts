// TC-UNIT-DEVUI-007 (component part): NumericField CMP-02 (REQ-U03-08, -09).
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { controlFactory, type FactoryMeta } from "../../src/lib/develop/controls/ControlFactory";
import NumericField from "../../src/lib/develop/controls/NumericField.svelte";
import Slider from "../../src/lib/develop/controls/Slider.svelte";
import { helpController } from "../../src/lib/help/help.action";
import { setLocale } from "../../src/lib/i18n";
import rawJson from "../fixtures/param_catalog.raw.json";

const EV = controlFactory.describe((rawJson as unknown as FactoryMeta[]).find((m) => m.path === "/exposure/ev")!);

afterEach(async () => {
  cleanup();
  helpController.close();
  await setLocale("vi");
});

async function open(value = 0) {
  const oncommit = vi.fn();
  const view = render(NumericField, { d: EV, value, oncommit });
  await fireEvent.click(view.getByRole("button"));
  const input = view.getByRole("textbox") as HTMLInputElement;
  const type = async (text: string, key?: string) => {
    await fireEvent.input(input, { target: { value: text } });
    if (key) await fireEvent.keyDown(input, { key });
  };
  const status = () => view.container.querySelector('[aria-live="polite"]')!.textContent;
  return { view, input, type, oncommit, status };
}

describe("NumericField", () => {
  it("opens focused with the bare number of the locale", async () => {
    const viField = await open(0.35);
    expect(viField.input.value).toBe("0,35");
    expect(document.activeElement).toBe(viField.input);
    cleanup();
    await setLocale("en");
    expect((await open(0.35)).input.value).toBe("0.35");
  });

  it("Enter accepts both decimal marks", async () => {
    for (const text of ["0,35", "0.35"]) {
      const f = await open();
      await f.type(text, "Enter");
      expect(f.oncommit).toHaveBeenCalledExactlyOnceWith(0.35);
      expect(f.view.queryByRole("textbox")).toBeNull();
      cleanup();
    }
  });

  it("out of range is clamped and announced", async () => {
    const f = await open();
    await f.type("7", "Enter");
    expect(f.oncommit).toHaveBeenCalledExactlyOnceWith(5);
    expect(f.status()).toContain("5,00 EV");
  });

  it("unreadable text marks the field, keeps it open and patches nothing", async () => {
    const f = await open();
    await f.type("abc", "Enter");
    expect(f.input.getAttribute("aria-invalid")).toBe("true");
    expect(f.status()).not.toBe("");
    await fireEvent.blur(f.input);
    expect(f.oncommit).not.toHaveBeenCalled();
  });

  it("Esc cancels, blur confirms, an untouched value patches nothing", async () => {
    const a = await open(1);
    await a.type("2", "Escape");
    expect(a.oncommit).not.toHaveBeenCalled();
    expect(a.view.getByRole("button").textContent).toContain("1,00 EV");
    cleanup();
    const b = await open(1);
    await b.type("2");
    await fireEvent.blur(b.input);
    expect(b.oncommit).toHaveBeenCalledExactlyOnceWith(2);
    cleanup();
    const c = await open(1);
    await fireEvent.blur(c.input);
    expect(c.oncommit).not.toHaveBeenCalled();
  });

  it("Enter on the slider opens the field and returns focus afterwards", async () => {
    const push = vi.fn();
    const view = render(Slider, { d: EV, value: 0, committer: { begin: () => "d", push, end: async () => {} } });
    const slider = view.getByRole("slider");
    await fireEvent.keyDown(slider, { key: "Enter" });
    const input = view.getByRole("textbox");
    await fireEvent.input(input, { target: { value: "1" } });
    await fireEvent.keyDown(input, { key: "Enter" });
    await tick();
    expect(push).toHaveBeenCalledExactlyOnceWith(EV.path, 1, undefined);
    expect(document.activeElement).toBe(slider);
  });
});
