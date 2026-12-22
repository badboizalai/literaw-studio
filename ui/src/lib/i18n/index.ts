// i18n facade (SPEC-F05). Components import this module only, never the adapter.
import meta from "../../../../locales/_meta.json";
import { paraglide, type I18nAdapter, type Params } from "./adapter.paraglide";
import { localeState } from "./adapter.state.svelte";
import type { MessageKey, ToolKey } from "./keys.gen";

export type { Params };
export type LocaleId = "vi" | "en" | (string & {});
export type ToolField = "label" | "tooltip_short" | "tooltip_long" | "guide_anchor";
export interface I18nPorts {
  save(id: LocaleId): Promise<void>;
  report(key: string, locale: LocaleId): void;
}
type Meta = Record<string, { name: string; fallback?: string | null; release?: boolean }>;

export function createI18n(adapter: I18nAdapter, locales: Meta, ports: I18nPorts, dev: boolean) {
  const state = localeState("vi");
  const warned = new Set<string>();

  const apply = (id: LocaleId) => {
    state.current = id;
    document.documentElement.lang = id;
  };
  const resolve = (key: string) => {
    for (const id of [state.current, locales[state.current]?.fallback ?? "en", "en"]) {
      const message = adapter.lookup(id, key);
      if (message) return { message, id };
    }
  };

  function t(key: MessageKey | (string & {}), params?: Params): string {
    const found = resolve(key);
    if (found?.id === state.current) return found.message(params);
    const warning = `${state.current}:${key}`;
    if (!warned.has(warning)) {
      warned.add(warning);
      ports.report(key, state.current);
    }
    if (dev) return `⟦${key}⟧`;
    return found ? found.message(params) : key;
  }

  apply("vi");
  return {
    locale: {
      get current(): LocaleId {
        return state.current;
      },
    },
    t,
    tTool: (key: ToolKey, field: ToolField, params?: Params) => t(`${key}.${field}`, params),
    has: (key: string) => resolve(key) !== undefined,
    /** Startup: apply the stored setting; null or unknown means vi, whatever the OS language is. */
    init(stored: string | null | undefined) {
      apply(stored && Object.hasOwn(locales, stored) ? stored : "vi");
    },
    async setLocale(id: LocaleId) {
      if (!Object.hasOwn(locales, id)) return;
      apply(id);
      await ports.save(id);
    },
    available: () =>
      Object.entries(locales).map(([id, m]) => ({ id, name: m.name, release: m.release ?? false })),
  };
}

// shortcut: in-memory until the settings_set / app_log_frontend commands exist; assign them here at startup.
export const ports: I18nPorts = {
  save: async () => {},
  report: (key, locale) => console.warn(`i18n: missing key ${key} (${locale})`),
};

export const { locale, t, tTool, has, init: initI18n, setLocale, available } = createI18n(
  paraglide,
  meta,
  ports,
  import.meta.env.DEV,
);
