// DOM glue for the help controller: one controller and at most one tooltip for the whole app (TT-04).
import { mount, unmount } from "svelte";
import { tTool } from "../i18n";
import type { MessageKey, ToolKey } from "../i18n/keys.gen";
import { createHelpController, type HelpState } from "./controller";
import HelpContent from "./HelpContent.svelte";
import { place } from "./position";
import { helpRegistry } from "./registry.svelte";

export interface HelpOptions {
  key: ToolKey;
  shortcut?: string[];
  disabledReasonKey?: MessageKey; // shown only while the control is disabled (TT-06)
  slider?: { defaultValue: number; format: (v: number) => string };
}
export type HelpParams = ToolKey | HelpOptions;

interface Entry {
  node: HTMLElement;
  options: HelpOptions;
}

const TOOLTIP_ID = "literaw-help";
const FOCUSABLE = 'button, input, select, textarea, a[href], [tabindex], [role="slider"]';
const entries = new Map<string, Entry>();
let nextId = 0;
let open: { id: string; phase: string; destroy(): void; host: HTMLElement; control: HTMLElement } | undefined;
let pointerHeld = false;
let restoringFocus = false;

/** Brush and menu code report suppression here: setDragging / setMenuOpen (TT-05). */
export const helpController = createHelpController({
  onChange: render,
  onOpenGuide(id) {
    const entry = entries.get(id);
    if (!entry) return;
    const { node, options } = entry;
    // The guide button is removed with the tooltip; put focus back on the control.
    const control = node.matches(FOCUSABLE) ? node : (node.querySelector<HTMLElement>(FOCUSABLE) ?? node);
    restoringFocus = true;
    control.focus();
    restoringFocus = false;
    const detail = { anchor: tTool(options.key, "guide_anchor"), sourceKey: options.key };
    window.dispatchEvent(new CustomEvent("help:open-guide", { detail }));
  },
});

const inside = (el: Element | undefined, other: EventTarget | null) =>
  other instanceof Node && !!el?.contains(other);

function describedBy(el: HTMLElement, add: boolean) {
  const ids = (el.getAttribute("aria-describedby") ?? "").split(" ").filter((v) => v && v !== TOOLTIP_ID);
  if (add) ids.push(TOOLTIP_ID);
  if (ids.length) el.setAttribute("aria-describedby", ids.join(" "));
  else el.removeAttribute("aria-describedby");
}

function hide() {
  const current = open;
  open = undefined; // first: removing a focused tooltip fires focusout, which re-enters here
  current?.destroy();
}

function render({ phase, key: id }: HelpState) {
  if ((phase !== "l1" && phase !== "l2") || !id) return hide();
  if (open?.id === id && open.phase === phase) return;
  hide();
  const entry = entries.get(id);
  if (!entry) return;
  const { node, options } = entry;
  const control = node.matches(FOCUSABLE) ? node : (node.querySelector<HTMLElement>(FOCUSABLE) ?? node);

  const host = document.createElement("div");
  host.id = TOOLTIP_ID;
  host.setAttribute("role", "tooltip");
  host.style.cssText = "position:fixed;left:0;top:0;z-index:1000";
  // Next to the control rather than in <body>, so Tab reaches the guide button.
  node.after(host);
  const content = mount(HelpContent, {
    target: host,
    props: {
      options,
      level: phase === "l2" ? 2 : 1,
      disabled: control.matches(':disabled, [aria-disabled="true"]'),
      onguide: () => helpController.openGuide(),
    },
  });
  host.addEventListener("pointerenter", () => helpController.tooltipEnter());
  host.addEventListener("pointerleave", () => helpController.tooltipLeave());
  host.addEventListener("focusin", () => helpController.tooltipEnter());
  host.addEventListener("focusout", (e) => {
    if (!inside(host, e.relatedTarget) && !inside(node, e.relatedTarget)) helpController.close();
  });
  describedBy(control, true);
  const stop = place(node, host, host.querySelector<HTMLElement>("[data-arrow]")!);
  open = {
    id,
    phase,
    host,
    control,
    destroy() {
      stop();
      describedBy(control, false);
      void unmount(content);
      host.remove();
    },
  };
}

function onKeyDown(e: KeyboardEvent) {
  if (e.repeat || (e.key !== "Shift" && e.key !== "F1" && e.key !== "Escape")) return;
  if (e.key === "F1") e.preventDefault();
  if (e.key === "Escape" && open && inside(open.host, document.activeElement)) {
    restoringFocus = true;
    open.control.focus();
    restoringFocus = false;
  }
  helpController.keyDown(e.key);
}
function onPointerDown(e: PointerEvent) {
  const target = e.target as Element;
  if (target.closest?.('input[type="range"], [role="slider"]')) helpController.setDragging(true);
  else if (open && !inside(open.host, target) && !inside(entries.get(open.id)?.node, target)) helpController.close();
}
function onPointerEnd() {
  pointerHeld = false;
  helpController.setDragging(false);
  helpController.pressEnd();
}

function listen(method: "addEventListener" | "removeEventListener") {
  window[method]("keydown", onKeyDown as EventListener, true);
  window[method]("pointerdown", onPointerDown as EventListener, true);
  window[method]("pointerup", onPointerEnd, true);
  window[method]("pointercancel", onPointerEnd, true);
}

const normalise = (p: HelpParams): HelpOptions => (typeof p === "string" ? { key: p } : p);

// Coverage tracking is stripped from release builds.
const track = (node: HTMLElement, key: ToolKey) =>
  import.meta.env.DEV || import.meta.env.MODE === "test" ? helpRegistry.register(node, key) : undefined;

/** `use:help={key}` or `use:help={{ key, shortcut, … }}`. */
export function help(node: HTMLElement, params: HelpParams) {
  const id = String(++nextId);
  const entry = { node, options: normalise(params) };
  if (!entries.size) listen("addEventListener");
  entries.set(id, entry);
  let untrack = track(node, entry.options.key);

  const handlers: Record<string, (e: Event) => void> = {
    pointerenter: (e) => (e as PointerEvent).pointerType !== "touch" && helpController.pointerEnter(id),
    pointerleave: (e) => (e as PointerEvent).pointerType !== "touch" && helpController.pointerLeave(id),
    pointerdown: (e) => {
      pointerHeld = true;
      if ((e as PointerEvent).pointerType === "touch") helpController.pressStart(id);
    },
    // Keyboard focus only: a click also focuses, but that is not a request for help.
    focusin: (e) => {
      const from = (e as FocusEvent).relatedTarget;
      if (!pointerHeld && !restoringFocus && !inside(node, from) && !inside(open?.host, from)) helpController.focus(id);
    },
    focusout: (e) => {
      const to = (e as FocusEvent).relatedTarget;
      if (!inside(node, to) && !inside(open?.host, to)) helpController.blur(id);
    },
  };
  for (const [type, fn] of Object.entries(handlers)) node.addEventListener(type, fn);

  return {
    update(next: HelpParams) {
      const previous = entry.options.key;
      entry.options = normalise(next);
      if (entry.options.key !== previous) {
        untrack?.();
        untrack = track(node, entry.options.key);
      }
      if (open?.id !== id) return;
      const { state } = helpController;
      hide();
      render(state);
    },
    /** The `?` button: opens L2 in every mode (TT-10). */
    explain: () => helpController.iconClick(id),
    destroy() {
      for (const [type, fn] of Object.entries(handlers)) node.removeEventListener(type, fn);
      if (helpController.state.key === id) helpController.close();
      entries.delete(id);
      untrack?.();
      if (!entries.size) listen("removeEventListener");
    },
  };
}
