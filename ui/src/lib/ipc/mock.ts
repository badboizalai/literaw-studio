import type { IpcError } from "./bindings";

type Handler = (args: Record<string, unknown> | undefined) => unknown;
type Internals = { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };

/** Replaces `window.__TAURI_INTERNALS__.invoke` with handlers by command name; throw an `IpcError` to fail. */
export function mockInvoke(table: Record<string, Handler>) {
  const w = window as unknown as { __TAURI_INTERNALS__?: Internals };
  w.__TAURI_INTERNALS__ = {
    invoke: async (cmd, args) => {
      const h = table[cmd];
      if (!h) throw `command ${cmd} not mocked`;
      return h(args);
    },
  };
}

export const ipcError = (code: IpcError["code"], messageKey: string): IpcError => ({
  code,
  messageKey,
  severity: "error",
  recoverable: false,
});
