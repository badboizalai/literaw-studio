import { untrack } from "svelte";
import { SvelteSet } from "svelte/reactivity";
import { compareStore, type CompareState } from "../canvas/compare/compareStore.svelte";
import { events } from "../ipc/bindings";

export interface TourSignal {
  event: string;
  payload?: Record<string, unknown>;
}

export function watchTourSignals(
  signal: (signal: TourSignal) => void,
  setDragging: (dragging: boolean) => void,
) {
  const exports = new SvelteSet<string>();
  let active = true;
  const send = (event: string, payload?: Record<string, unknown>) => {
    if (active) signal({ event, payload });
  };
  const adjusted = new SvelteSet<string>();
  let helpKey: string | undefined;
  function rememberInput(event: Event) {
    helpKey = event.target instanceof Element
      ? event.target.closest<HTMLElement>("[data-help-key]")?.dataset.helpKey
      : undefined;
  }
  function keydown(event: KeyboardEvent) {
    if (event.key === "Tab" || event.key === "Escape") helpKey = undefined;
    else if (!event.ctrlKey && !event.metaKey && !event.altKey) rememberInput(event);
  }
  const listeners = [
    events.devParamsChanged.listen(({ payload }) => {
      send("dev://params-changed", payload);
      if (payload.source !== "ui" || !helpKey || adjusted.has(helpKey)) return;
      adjusted.add(helpKey);
      send("ui:adjusted", { helpKey });
    }),
    events.jobProgress.listen(({ payload }) => {
      if (payload.kind === "export.single" || payload.kind === "export.batch") exports.add(payload.jobId);
    }),
    events.jobDone.listen(({ payload }) => {
      if (exports.delete(payload.jobId)) send("export:done");
    }),
    events.jobFailed.listen(({ payload }) => exports.delete(payload.jobId)),
    events.jobCancelled.listen(({ payload }) => exports.delete(payload.jobId)),
  ].map((listener) => listener.catch(() => console.warn("onboarding: tour event subscription failed")));

  const pointers = new SvelteSet<number>();
  function down(event: PointerEvent) {
    rememberInput(event);
    pointers.add(event.pointerId);
    setDragging(true);
  }
  function up(event: PointerEvent) {
    if (pointers.delete(event.pointerId) && !pointers.size) setDragging(false);
  }
  function blur() {
    helpKey = undefined;
    if (!pointers.size) return;
    pointers.clear();
    setDragging(false);
  }
  const help = (event: Event) => send("help:open-guide", (event as CustomEvent<TourSignal["payload"]>).detail);
  window.addEventListener("keydown", keydown, true);
  window.addEventListener("pointerdown", down, true);
  window.addEventListener("pointerup", up, true);
  window.addEventListener("pointercancel", up, true);
  window.addEventListener("blur", blur);
  window.addEventListener("help:open-guide", help);

  let comparison = $state.raw<CompareState>();
  let previous = false;
  const stopPeek = $effect.root(() => {
    $effect(() => {
      const peek = comparison?.peek ?? false;
      if (peek && !previous) untrack(() => send("compare:peek"));
      previous = peek;
    });
  });

  function stop() {
    active = false;
    stopPeek();
    for (const listener of listeners) void listener.then((stop) => stop?.());
    window.removeEventListener("keydown", keydown, true);
    window.removeEventListener("pointerdown", down, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", up, true);
    window.removeEventListener("blur", blur);
    window.removeEventListener("help:open-guide", help);
  }

  return {
    stop,
    showModule(module: string) {
      helpKey = undefined;
      send("module:shown", { module });
    },
    watchImage(imageId: string) {
      comparison = compareStore.get(imageId);
    },
  };
}
