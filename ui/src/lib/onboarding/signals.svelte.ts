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
  const listeners = [
    events.devParamsChanged.listen(({ payload }) => send("dev://params-changed", payload)),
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
    pointers.add(event.pointerId);
    setDragging(true);
  }
  function up(event: PointerEvent) {
    if (pointers.delete(event.pointerId) && !pointers.size) setDragging(false);
  }
  function blur() {
    if (!pointers.size) return;
    pointers.clear();
    setDragging(false);
  }
  const help = (event: Event) => send("help:open-guide", (event as CustomEvent<TourSignal["payload"]>).detail);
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
    window.removeEventListener("pointerdown", down, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", up, true);
    window.removeEventListener("blur", blur);
    window.removeEventListener("help:open-guide", help);
  }

  return {
    stop,
    watchImage(imageId: string) {
      comparison = compareStore.get(imageId);
    },
  };
}
