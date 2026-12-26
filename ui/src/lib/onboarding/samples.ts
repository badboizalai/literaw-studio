import { commands } from "../ipc/bindings";
import { LiteRawError, unwrap } from "../ipc/client";

export async function openSample(id: string): Promise<string> {
  const { path } = await unwrap(commands.samplesOpen(id));
  const { imageId } = await unwrap(commands.libOpenPath(path));
  if (imageId === null) {
    throw new LiteRawError({
      code: "E_NOT_FOUND", messageKey: "common.error.not_found", severity: "warning", recoverable: true,
    });
  }
  return imageId;
}
