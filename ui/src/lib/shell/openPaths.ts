// Dropped and command-line paths (REQ-U01-14, -15).
import { emit, listen } from "@tauri-apps/api/event";
import { commands, events } from "../ipc/bindings";
import { LiteRawError, unwrap } from "../ipc/client";
import { showIpcError } from "./hosts/showIpcError";
import { toasts } from "./hosts/ToastHost.svelte";

type Target = "library" | "edit";

/** Opens the first path that can be opened and says which module shows it. */
export async function openPaths(paths: string[]): Promise<Target | "unsupported"> {
  let unsupported = false;
  for (const path of paths) {
    try {
      const { imageId } = await unwrap(commands.libOpenPath(path));
      // shortcut: the image is not opened in a develop session; call it here once that command exists.
      return imageId ? "edit" : "library";
    } catch (e) {
      if (!(e instanceof LiteRawError)) throw e;
      if (e.ipc.params?.reason === "unsupported_file") unsupported = true;
      else showIpcError(e.ipc);
    }
  }
  if (unsupported) toasts.show({ messageKey: "common.shell.drop.unsupported", severity: "warning" });
  return "unsupported";
}

/** Listens for drops and for paths from the host; returns the cleanup. */
export function watchOpenPaths(onOpened: (target: Target) => void): () => void {
  const open = async ({ payload }: { payload: { paths: string[] } }) => {
    const target = await openPaths(payload.paths);
    if (target !== "unsupported") onOpened(target);
  };
  const fromHost = events.appOpenPaths.listen(open);
  const dropped = listen("tauri://drag-drop", open);
  // Without a catch here, a failed subscription stays unhandled until unmount.
  dropped.catch(console.warn);
  // The host holds the command-line paths until it hears this.
  fromHost.then(() => emit("app://open-paths-ready")).catch(console.warn);
  return () => {
    for (const listener of [fromHost, dropped]) listener.then((stop) => stop()).catch(console.warn);
  };
}
