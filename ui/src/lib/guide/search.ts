// Main-thread client. The worker starts on the first non-blank query.
import type { GuideHit, GuideSearchOptions, SearchReply, SearchRequest } from "./guideSearch.worker";

export type { GuideHit, GuideSearchOptions };

let worker: Worker | undefined;
let nextId = 0;
const pending = new Map<number, { resolve: (hits: GuideHit[]) => void; reject: (error: Error) => void }>();

function start(): Worker {
  if (worker) return worker;
  const instance = new Worker(new URL("./guideSearch.worker.ts", import.meta.url), { type: "module" });
  instance.onmessage = ({ data }: MessageEvent<SearchReply>) => {
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if ("error" in data) request.reject(new Error(data.error));
    else request.resolve(data.hits);
  };
  instance.onerror = (event) => {
    instance.terminate();
    worker = undefined;
    for (const request of pending.values()) request.reject(new Error(event.message));
    pending.clear();
  };
  worker = instance;
  return instance;
}

export async function searchGuide(query: string, options: GuideSearchOptions = {}): Promise<GuideHit[]> {
  if (!query.trim()) return [];
  const instance = start();
  const id = nextId++;
  return new Promise((resolve, reject) => {
    const request: SearchRequest = { id, query, options };
    instance.postMessage(request);
    pending.set(id, { resolve, reject });
  });
}
