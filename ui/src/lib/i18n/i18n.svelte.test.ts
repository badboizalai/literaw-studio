import { flushSync } from "svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import en from "../../../../locales/en.json";
import viJson from "../../../../locales/vi.json";
import meta from "../../../../locales/_meta.json";
import { compileI18n } from "../../../i18n.compile.mjs";
import { createAdapter } from "./adapter.paraglide";
import { available, createI18n, has, initI18n, locale, ports, setLocale, t, tTool, type Params } from "./index";

const cancel = { vi: viJson.common.button.cancel, en: en.common.button.cancel };

beforeEach(async () => {
  ports.save = async () => {};
  await setLocale("vi");
});

describe("i18n facade", () => {
  // TC-UNIT-I18N-005
  it("updates the DOM and html[lang] on setLocale, without reload", async () => {
    const unload = vi.fn();
    window.addEventListener("beforeunload", unload);
    const stop = $effect.root(() => {
      $effect(() => {
        document.body.textContent = t("common.button.cancel");
      });
    });
    flushSync();
    expect(document.body.textContent).toBe(cancel.vi);

    await setLocale("en");
    flushSync();
    expect(document.body.textContent).toBe(cancel.en);
    expect(document.documentElement.lang).toBe("en");
    expect(locale.current).toBe("en");
    expect(unload).not.toHaveBeenCalled();
    stop();
    window.removeEventListener("beforeunload", unload);
  });

  // TC-UNIT-I18N-006
  it("defaults to vi, persists the choice and restores it", async () => {
    Object.defineProperty(navigator, "language", { value: "en-US", configurable: true });
    initI18n(null);
    expect(locale.current).toBe("vi");
    expect(document.documentElement.lang).toBe("vi");

    const save = vi.fn(async () => {});
    ports.save = save;
    await setLocale("en");
    expect(save).toHaveBeenCalledExactlyOnceWith("en");

    initI18n("vi");
    initI18n("en"); // "restart" with the stored value
    expect(locale.current).toBe("en");
    expect(save).toHaveBeenCalledOnce(); // restoring does not write back

    initI18n("xx"); // unknown stored value
    expect(locale.current).toBe("vi");
    await setLocale("xx");
    expect(locale.current).toBe("vi");
  });

  it("resolves tool fields, params and existence", async () => {
    await setLocale("en");
    expect(tTool("batch.apply.preset_all", "label")).toBe(en.batch.apply.preset_all.label);
    expect(has("common.button.cancel")).toBe(true);
    expect(has("no.such.key")).toBe(false);
    expect(available().map((l) => l.id)).toEqual(Object.keys(meta));
  });

  // TC-INT-RAW-011
  it("renders unsupported RAW guidance with or without camera metadata", async () => {
    const key = "common.error.decode_unsupported_camera";
    const withoutCamera: (Params | undefined)[] = [undefined, { detected: "Jpeg" }, { make: "", model: "" }];
    for (const id of ["vi", "en"]) {
      await setLocale(id);
      expect(t(key, { make: "Nikon", model: "Z 8" })).toMatch(/Nikon Z 8.*DNG/);
      for (const params of withoutCamera) {
        expect(t(key, params)).toContain("DNG");
        expect(t(key, params)).not.toMatch(/undefined|null| {2}/);
      }
    }
  });

  // TC-UNIT-I18N-007
  it("falls back to en in prod, marks the key in dev, warns once", () => {
    const only = (l: string, key: string) => (l === "en" && key === "a.b" ? () => "from en" : undefined);
    const demo = { vi: { name: "V", fallback: "en" }, zh: { name: "Z", fallback: "en" } };
    for (const [dev, expected, unknown] of [
      [false, "from en", "nope"],
      [true, "⟦a.b⟧", "⟦nope⟧"],
    ] as const) {
      const report = vi.fn();
      const i18n = createI18n({ lookup: only }, demo, { save: async () => {}, report }, dev);
      i18n.init("zh");
      expect(i18n.t("a.b")).toBe(expected);
      expect(i18n.t("a.b")).toBe(expected);
      expect(report).toHaveBeenCalledExactlyOnceWith("a.b", "zh");
      expect(i18n.t("nope")).toBe(unknown);
    }
  });

  // TC-UNIT-I18N-010
  it("loads a new locale from locales/zh.json + _meta.json only", async () => {
    const root = join(process.cwd(), ".i18n-build/test-zh");
    const dir = join(root, "locales");
    rmSync(root, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
    cpSync(join(process.cwd(), "../locales"), dir, { recursive: true });
    const demo = JSON.parse(readFileSync(join(dir, "_meta.json"), "utf8"));
    demo.zh = { name: "中文", fallback: "en", release: false };
    writeFileSync(join(dir, "_meta.json"), JSON.stringify(demo));
    writeFileSync(join(dir, "zh.json"), JSON.stringify({ common: { button: { cancel: "取消" } } }));
    await compileI18n(dir, root);

    const messages = await import(/* @vite-ignore */ join(root, "paraglide/messages/_index.js"));
    const missing = JSON.parse(readFileSync(join(root, "missing.json"), "utf8"));
    const ports = { save: async () => {}, report: vi.fn() };
    const i18n = createI18n(createAdapter(messages, missing), demo, ports, false);
    expect(i18n.available()).toContainEqual({ id: "zh", name: "中文", release: false });
    await i18n.setLocale("zh");
    expect(i18n.t("common.button.cancel")).toBe("取消");
    expect(i18n.t("common.button.close")).toBe(en.common.button.close); // not Paraglide's vi fallback
  }, 60_000);
});
