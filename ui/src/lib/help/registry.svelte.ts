// Runtime coverage registry (REQ-U05-12). Dev and test builds only.
// Shapes follow SPEC-U05 contracts/help_types.ts.
/* eslint-disable svelte/prefer-svelte-reactivity -- WeakRef bookkeeping; createSubscriber provides reactivity */
import { createSubscriber } from "svelte/reactivity";
import { paraglide } from "../i18n/adapter.paraglide";
import type { ToolKey } from "../i18n/keys.gen";

export interface HelpCoverageSnapshot {
  route: string;
  uiLevel: "oneclick" | "basic" | "advanced";
  interactiveWithoutKey: string[];
  keys: ToolKey[];
}

const FIELDS = ["label", "tooltip_short", "tooltip_long", "guide_anchor"];
const INTERACTIVE =
  "button, input, select, textarea, [role=slider], [role=menuitem], [role=tab], [role=switch], [role=checkbox]";

function selector(el: Element) {
  const role = el.getAttribute("role");
  return el.localName + (el.id ? `#${el.id}` : "") + (role ? `[role=${role}]` : "");
}

export function createHelpRegistry() {
  const refs = new Map<ToolKey, Set<WeakRef<Element>>>();
  let notify = () => {};
  const subscribe = createSubscriber((update) => {
    notify = update;
    return () => (notify = () => {});
  });

  /** Live elements of a key; collected ones are pruned. */
  function elements(key: ToolKey): Element[] {
    const set = refs.get(key);
    const live: Element[] = [];
    for (const ref of set ?? []) {
      const el = ref.deref();
      if (el) live.push(el);
      else set!.delete(ref);
    }
    if (set && !set.size) refs.delete(key);
    return live;
  }

  function mounted(): ReadonlyMap<ToolKey, number> {
    subscribe();
    const counts = new Map<ToolKey, number>();
    for (const key of [...refs.keys()]) {
      const count = elements(key).length;
      if (count) counts.set(key, count);
    }
    return counts;
  }

  return {
    elements,
    mounted,
    register(el: Element, key: ToolKey): () => void {
      const ref = new WeakRef(el);
      let set = refs.get(key);
      if (!set) refs.set(key, (set = new Set()));
      set.add(ref);
      notify();
      return () => {
        if (!set.delete(ref)) return;
        if (!set.size && refs.get(key) === set) refs.delete(key);
        notify();
      };
    },
    /** Mounted keys without all four fields in `locale` (no fallback). */
    missing(locale: string): ToolKey[] {
      return [...mounted().keys()].filter((key) =>
        FIELDS.some((field) => !paraglide.lookup(locale, `${key}.${field}`)?.().trim()),
      );
    },
    snapshot(): HelpCoverageSnapshot {
      const keys = [...mounted().keys()].sort();
      const covered = keys.flatMap(elements);
      const data = (name: string) => document.querySelector(`[data-${name}]`)?.getAttribute(`data-${name}`);
      return {
        route: data("module") ?? "",
        // shortcut: nothing renders data-ui-level yet; the UI level setting (SPEC-U01) must set it.
        uiLevel: (data("ui-level") as HelpCoverageSnapshot["uiLevel"] | undefined) ?? "basic",
        interactiveWithoutKey: [...document.querySelectorAll(INTERACTIVE)]
          .filter((el) => !el.closest('[aria-hidden="true"]') && !el.hasAttribute("data-help-key"))
          .filter((el) => !covered.some((host) => host.contains(el)))
          .map(selector),
        keys,
      };
    },
  };
}

export const helpRegistry = /* @__PURE__ */ createHelpRegistry(); // PURE: lets release drop it

declare global {
  interface Window {
    __literawHelp?: ReturnType<typeof createHelpRegistry>;
  }
}
if (import.meta.env.DEV || import.meta.env.MODE === "test") window.__literawHelp = helpRegistry;
