// Heal / Clone / Remove state of one session -> `heal_*` (SPEC-M06 contracts/ipc-heal.md, T-M06-12).
import { SvelteSet } from "svelte/reactivity";
import { commands, events, type HealMode } from "../../../ipc/bindings";
import { LiteRawError, normalizeError, unwrap } from "../../../ipc/client";
import { showIpcError } from "../../../shell/hosts/showIpcError";
import { toasts } from "../../../shell/hosts/ToastHost.svelte";

export type Point = [number, number];
export interface HealItem {
  id: string;
  mode: HealMode;
  r: number;
  feather: number;
  opacity: number;
  /** Handles in frame V, L0 pixels. */
  target: Point | null;
  source: Point | null;
}
export interface Brush { r: number; feather: number; opacity: number }
type Patch = Partial<Brush> & { viewPt?: Point; sourceViewPt?: Point };

export const MIN_R = 0.001;
export const MAX_R = 0.25;

export class HealController {
  /** The tool that is on; `null` = none. */
  mode = $state.raw<HealMode | null>(null);
  brush = $state.raw<Brush>({ r: 0.01, feather: 50, opacity: 1 });
  ops = $state.raw<HealItem[]>([]);
  selected = $state.raw<string | null>(null);
  /** Manual source of the next Heal/Clone op, frame V. */
  source = $state.raw<Point | null>(null);
  /** The next click or Enter sets `source`. */
  picking = $state(false);
  readonly busy = new SvelteSet<string>();

  #tail: Promise<unknown> = Promise.resolve();
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- a send queue, never rendered
  #queued = new Map<string, Patch>();
  #listed = 0;
  #gen = 0;

  constructor(readonly sessionId: string) {}

  get current(): HealItem | undefined {
    return this.ops.find((op) => op.id === this.selected);
  }

  /** Listens until the returned function is called. */
  connect(): () => void {
    const subs = [
      events.devHealState.listen(({ payload: p }) => {
        if (p.sessionId !== this.sessionId || p.gen < this.#gen) return;
        this.#gen = p.gen;
        if (p.state === "preview" || p.state === "computing") this.busy.add(p.opId);
        else this.busy.delete(p.opId);
        if (p.state === "failed" && p.error) showIpcError(p.error);
      }),
      // Undo, redo and edits of the geometry move or drop handles.
      events.devHistoryChanged.listen(({ payload }) => {
        if (payload.sessionId === this.sessionId) void this.refresh();
      }),
    ];
    for (const sub of subs) sub.catch(console.warn);
    void this.refresh();
    return () => subs.forEach((sub) => void sub.then((off) => off()).catch(console.warn));
  }

  async refresh(): Promise<void> {
    const asked = ++this.#listed;
    try {
      const list = await unwrap(commands.healList(this.sessionId));
      if (asked !== this.#listed || !list) return;
      this.ops = list.ops.map(({ op, target, source }) => {
        const stored = op as { id: string; mode: HealMode; feather: number; opacity: number; shape: { r: number } };
        return { id: stored.id, mode: stored.mode, feather: stored.feather, opacity: stored.opacity,
          r: stored.shape.r, target: target as Point | null, source: source as Point | null };
      });
      for (const id of this.busy) if (!this.ops.some((op) => op.id === id)) this.busy.delete(id);
    } catch (error) {
      this.#report(error);
    }
  }

  #report(error: unknown) {
    const ipc = error instanceof LiteRawError ? error.ipc : normalizeError(error);
    if (ipc.params?.reason === "region_too_large")
      return toasts.show({ messageKey: "retouch.heal.region_too_large.tooltip_short", severity: "warning" });
    showIpcError(ipc);
  }

  /** One command at a time, so History keeps the order of the gestures. */
  #run(call: () => Promise<unknown>): Promise<void> {
    const next = this.#tail.then(call).catch((error) => this.#report(error)).then(() => this.refresh());
    this.#tail = next;
    return next;
  }

  toggle(mode: HealMode): void {
    this.mode = this.mode === mode ? null : mode;
    this.picking = false;
    this.source = null;
  }

  #request() {
    const { r, feather, opacity } = this.brush;
    const mode = this.mode!;
    return { mode, r, feather, opacity, source: mode === "remove" ? null : this.source };
  }

  spot(viewPt: Point): Promise<void> {
    const q = this.#request();
    this.source = null;
    this.selected = null;
    return this.#run(() => unwrap(commands.healAdd(this.sessionId, q.mode, viewPt, q.r, q.feather, q.opacity, q.source, null)));
  }

  /** `points` are `[x, y, pressure, tMs]` in frame V. */
  stroke(points: [number, number, number, number][]): Promise<void> {
    const q = this.#request();
    this.source = null;
    this.selected = null;
    return this.#run(async () => {
      const { strokeId } = await unwrap(
        commands.healStrokeBegin(this.sessionId, q.mode, q.r, q.feather, q.opacity, q.source, null));
      try {
        for (let at = 0; at < points.length; at += 256)
          await unwrap(commands.healStrokeAppend(strokeId, points.slice(at, at + 256)));
      } catch (error) {
        await unwrap(commands.healStrokeCancel(strokeId)).catch(console.warn);
        throw error;
      }
      await unwrap(commands.healStrokeEnd(strokeId));
    });
  }

  /** While one update is in flight, later values of the same gesture are merged into one. */
  update(opId: string, patch: Patch, gesture: string): void {
    const key = `${opId}/${gesture}`;
    const waiting = this.#queued.get(key);
    this.#queued.set(key, { ...waiting, ...patch });
    if (waiting) return;
    void this.#run(async () => {
      const latest = this.#queued.get(key)!;
      this.#queued.delete(key);
      await unwrap(commands.healUpdate(this.sessionId, opId, latest, gesture));
    });
  }

  /** Changes the selected op, else the brush of the next one. */
  set(field: keyof Brush, value: number): void {
    const clamped = field === "r" ? Math.min(Math.max(value, MIN_R), MAX_R) : value;
    if (this.current) this.update(this.current.id, { [field]: clamped }, field);
    this.brush = { ...this.brush, [field]: clamped };
  }

  resize(step: 1 | -1): void {
    this.set("r", (this.current?.r ?? this.brush.r) * (step > 0 ? 1.2 : 1 / 1.2));
  }

  pickAgain(): void {
    const id = this.current?.id;
    if (id) void this.#run(() => unwrap(commands.healPickAgain(this.sessionId, id)));
  }

  remove(opId: string): void {
    if (this.selected === opId) this.selected = null;
    void this.#run(() => unwrap(commands.healRemoveOp(this.sessionId, opId)));
  }

  clearAll(): void {
    this.selected = null;
    void this.#run(() => unwrap(commands.healClearAll(this.sessionId)));
  }

  /** Not queued: it has to overtake the work it stops. */
  cancel(opId: string): void {
    this.busy.delete(opId);
    void unwrap(commands.healCancel(this.sessionId, opId)).catch((error) => this.#report(error));
  }
}
