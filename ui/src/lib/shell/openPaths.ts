// Dropped and command-line paths (REQ-U01-14, -15).
import { emit, listen } from "@tauri-apps/api/event";
import { commands, events } from "../ipc/bindings";
import { LiteRawError, unwrap } from "../ipc/client";
import { presetDropZone } from "../preset/drop";
import { showIpcError } from "./hosts/showIpcError";
import { toasts } from "./hosts/ToastHost.svelte";

type Target = "library" | "edit";
type Drop = { paths: string[]; position?: { x: number; y: number } };

export const LUT_FILE = /\.(cube|png|tiff?)$/i;

/** The LUT drop zone under a native drop, if any: those files are imported there, not opened. */
export function lutDropZone({ paths, position }: Drop): Element | null {
  if (!position || !paths.some((p) => LUT_FILE.test(p))) return null;
  const at = document.elementFromPoint?.(position.x / devicePixelRatio, position.y / devicePixelRatio);
  return at?.closest('[data-drop="lut"]') ?? null;
}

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

/** True once the host has handed over paths: the app was opened with files (REQ-D06-03). */
export let openedByHost = false;

/** Listens for drops and for paths from the host; returns the cleanup. */
export function watchOpenPaths(onOpened: (target: Target) => void): () => void {
  const open = async ({ payload }: { payload: Drop }) => {
    if (lutDropZone(payload) || presetDropZone(payload)) return;
    const target = await openPaths(payload.paths);
    if (target !== "unsupported") onOpened(target);
  };
  const fromHost = events.appOpenPaths.listen((event) => {
    openedByHost = true;
    void open(event);
  });
  const dropped = listen("tauri://drag-drop", open);
  // Without a catch here, a failed subscription stays unhandled until unmount.
  dropped.catch(console.warn);
  // The host holds the command-line paths until it hears this.
  fromHost.then(() => emit("app://open-paths-ready")).catch(console.warn);
  return () => {
    for (const listener of [fromHost, dropped]) listener.then((stop) => stop()).catch(console.warn);
  };
}
