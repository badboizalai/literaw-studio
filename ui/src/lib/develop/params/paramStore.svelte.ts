// Params of one session, one signal per leaf path: a control re-runs only when its own value changes.
import { SvelteMap } from "svelte/reactivity";
import { commands, events, type DevParamsChanged, type ParamMeta } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";

/** Leaf path (JSON Pointer) -> value. */
export type Leaves = ReadonlyMap<string, unknown>;

// #confirmed and #local are plain Maps on purpose: bookkeeping no control reads.
/* eslint-disable svelte/prefer-svelte-reactivity */
export class DevelopParamStore {
  readonly #defaults: Leaves;
  /** What the controls show. */
  readonly #values: SvelteMap<string, unknown>;
  /** What the core holds, as far as we know. */
  #confirmed: Map<string, unknown>;
  /** Edits the core has not answered yet; a snapshot must not overwrite them. */
  readonly #local = new Map<string, unknown>();
  /** Version of the last snapshot applied. */
  #synced = -1;
  /** Newest version made by our own patches. */
  #acked = -1;
  /** Newest version announced with source `ui`, ours or not. */
  #announced = -1;

  /** `catalog` must be of this session: its defaults depend on the source kind. */
  constructor(
    readonly sessionId: string,
    catalog: readonly ParamMeta[],
  ) {
    this.#defaults = new Map(catalog.map((m) => [m.path, m.default]));
    this.#values = new SvelteMap(this.#defaults);
    this.#confirmed = new Map(this.#defaults);
  }

  /** Reactive. `undefined` = not in the catalog and not set. */
  get(path: string): unknown {
    return this.#values.get(path);
  }

  /** Leaves written by `value` at `path`; `null` means default, for a leaf or a whole section. */
  expand(path: string, value: unknown): [string, unknown][] {
    if (value === null) {
      return [...this.#values.keys()]
        .filter((p) => p === path || p.startsWith(`${path}/`))
        .map((p) => [p, this.#defaults.get(p)]);
    }
    if (this.#defaults.has(path) || typeof value !== "object" || Array.isArray(value)) return [[path, value]];
    return Object.entries(value as object).flatMap(([k, v]) => this.expand(`${path}/${k}`, v));
  }

  /** Subscribes to `dev://params-changed`, then loads. Call the result to unsubscribe. */
  async connect(): Promise<() => void> {
    const unlisten = await events.devParamsChanged.listen((e) => void this.onParamsChanged(e.payload));
    try {
      await this.load();
    } catch (e) {
      unlisten();
      throw e;
    }
    return unlisten;
  }

  async load(): Promise<void> {
    let r;
    // A snapshot older than our newest patch lacks it: ask again.
    do r = await unwrap(commands.devGetParams(this.sessionId));
    while (r.paramsVersion < this.#acked);
    if (r.paramsVersion < this.#synced) return;
    this.#synced = r.paramsVersion;
    this.#confirmed = new Map([...this.#defaults, ...this.expand("", r.params)]);
    for (const p of new Set([...this.#values.keys(), ...this.#confirmed.keys()])) this.#show(p);
  }

  async onParamsChanged(e: DevParamsChanged): Promise<void> {
    if (e.sessionId !== this.sessionId) return;
    if (e.source === "ui") {
      this.#announced = Math.max(this.#announced, e.version);
      await this.#followUi();
    } else if (e.version > this.#synced) {
      await this.#reload();
    }
  }

  /** Shows an edit before the core has answered. */
  edit(leaves: Leaves): void {
    for (const [p, v] of leaves) {
      this.#local.set(p, v);
      this.#values.set(p, v);
    }
  }

  /** The core accepted `leaves` as `version`. */
  ack(leaves: Leaves, version: number): void {
    this.#acked = Math.max(this.#acked, version);
    for (const [p, v] of leaves) this.#confirmed.set(p, v);
    this.#release(leaves);
    void this.#followUi();
  }

  /** The core refused `leaves`: back to its values, except where a newer edit is waiting. */
  async reject(leaves: Leaves): Promise<void> {
    this.#release(leaves);
    await this.#reload();
  }

  #release(leaves: Leaves): void {
    for (const [p, v] of leaves) {
      if (Object.is(this.#local.get(p), v)) this.#local.delete(p);
      this.#show(p);
    }
  }

  #show(path: string): void {
    if (!this.#local.has(path)) this.#values.set(path, this.#confirmed.get(path));
  }

  /** The event of our own patch can beat its reply, so `ui` events are judged once all are answered. */
  async #followUi(): Promise<void> {
    if (this.#local.size === 0 && this.#announced > Math.max(this.#acked, this.#synced)) await this.#reload();
  }

  /** Fails only when the session is gone; the last known values stay. */
  async #reload(): Promise<void> {
    await this.load().catch(() => {});
  }
}
