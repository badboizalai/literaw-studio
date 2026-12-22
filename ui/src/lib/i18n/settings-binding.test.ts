import { beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../../../locales/en.json";
import { applyLocaleSetting } from "./settings-binding";
import { locale, ports, setLocale, t } from "./index";

beforeEach(async () => {
  ports.save = async () => {};
  await setLocale("vi");
});

describe("TC-UNIT-TIP-004 locale setting binding", () => {
  // TC-UNIT-TIP-004
  it("TC-UNIT-TIP-004 settings locale change switches t() and html[lang] without saving back", () => {
    const save = vi.fn(async () => {});
    ports.save = save;
    applyLocaleSetting("en");
    expect(locale.current).toBe("en");
    expect(t("common.button.cancel")).toBe(en.common.button.cancel);
    expect(document.documentElement.lang).toBe("en");
    expect(save).not.toHaveBeenCalled();
  });

  // TC-UNIT-TIP-004
  it("TC-UNIT-TIP-004 null or unknown stored locale falls back to vi", () => {
    applyLocaleSetting("en");
    applyLocaleSetting("xx");
    expect(locale.current).toBe("vi");
    applyLocaleSetting(null);
    expect(locale.current).toBe("vi");
  });
});
