// Edits of the Develop controls -> `dev_set_params` (REQ-U03-04, -13, -34).
import { commands } from "../../ipc/bindings";
import { LiteRawError, normalizeError, throttleLatest, unwrap } from "../../ipc/client";
import { showIpcError } from "../../shell/hosts/showIpcError";
import type { DevelopParamStore } from "./paramStore.svelte";

type Batch = {
  /** Edits of the same group that are still waiting go out as one patch. */
  group: string;
  coalesceKey: string | null;
  label: string | null;
  patch: Record<string, unknown>;
  leaves: Map<string, unknown>;
};

/** The core merges equal keys that follow each other, so no two committers may reuse one. */
let drags = 0;

function setAt(patch: Record<string, unknown>, path: string, value: unknown): void {
  const keys = path.split("/").slice(1);
  const leaf = keys.pop() as string;
  let node = patch;
  for (const k of keys) node = (node[k] ??= {}) as Record<string, unknown>;
  node[leaf] = value;
}

export class ParamCommitter {
  #queue: Batch[] = [];
  /** Calls run one at a time: two in flight could reach the core in the wrong order. */
  #tail: Promise<void> = Promise.resolve();
  readonly #tick: () => void;
  /** Drags that already showed their error. */
  readonly #failed = new Set<string>();

  constructor(
    private readonly store: DevelopParamStore,
    raf?: (cb: () => void) => unknown,
  ) {
    this.#tick = throttleLatest(() => void this.#flush(), raf);
  }

  /** Starts a drag. The returned id, `<path>#<n>`, is also its `coalesceKey`. */
  begin(path: string): string {
    return `${path}#${++drags}`;
  }

  /** Shows `value` now and sends it with the next frame. Without `dragId` it is a History step of its own. */
  push(path: string, value: unknown, dragId?: string): void {
    const group = dragId ?? path;
    let batch = this.#queue.at(-1);
    if (batch?.group !== group) {
      batch = { group, coalesceKey: dragId ?? null, label: null, patch: {}, leaves: new Map() };
      this.#queue.push(batch);
    }
    const leaves = new Map(this.store.expand(path, value));
    if (value === null) setAt(batch.patch, path, null);
    else for (const [p, v] of leaves) setAt(batch.patch, p, v);
    for (const [p, v] of leaves) batch.leaves.set(p, v);
    this.store.edit(leaves);
    this.#tick();
  }

  /** Ends a drag: sends what is left at once, resolves when the core has answered. */
  async end(dragId: string): Promise<void> {
    await this.#flush();
    this.#failed.delete(dragId);
  }

  /** A patch computed by the core (Auto tone), as one History step with its own label. */
  apply(patch: unknown, label: string): Promise<void> {
    const leaves = new Map(this.store.expand("", patch));
    this.#queue.push({ group: label, coalesceKey: null, label, patch: patch as Record<string, unknown>, leaves });
    this.store.edit(leaves);
    return this.#flush();
  }

  /** `sections` are top-level keys such as `tone`. */
  reset(scope: "section" | "all", sections: string[] = []): Promise<void> {
    if (scope === "all") return this.#resetAll();
    const leaves = new Map(sections.flatMap((s) => this.store.expand(`/${s}`, null)));
    const patch = Object.fromEntries(sections.map((s) => [s, null]));
    this.#queue.push({ group: "reset", coalesceKey: null, label: "reset", patch, leaves });
    this.store.edit(leaves);
    return this.#flush();
  }

  /** The new values come with `dev://params-changed{source:"reset"}`. */
  #resetAll(): Promise<void> {
    return this.#enqueue(async () => {
      await this.#send();
      try {
        await unwrap(commands.devResetParams(this.store.sessionId, "all", null));
      } catch (e) {
        this.#report(e);
      }
    });
  }

  #flush(): Promise<void> {
    return this.#enqueue(() => this.#send());
  }

  #enqueue(task: () => Promise<void>): Promise<void> {
    return (this.#tail = this.#tail.then(task));
  }

  async #send(): Promise<void> {
    for (const { group, coalesceKey, label, patch, leaves } of this.#queue.splice(0)) {
      try {
        const r = await unwrap(commands.devSetParams(this.store.sessionId, patch, label, coalesceKey));
        this.store.ack(leaves, r.paramsVersion);
      } catch (e) {
        if (!this.#failed.has(group)) this.#report(e);
        if (coalesceKey !== null) this.#failed.add(group);
        await this.store.reject(leaves);
      }
    }
  }

  #report(e: unknown): void {
    showIpcError(e instanceof LiteRawError ? e.ipc : normalizeError(e));
  }
}
