export const PACK_FILE = /\.literaw-pack$/i;

type Drop = { paths: string[]; position?: { x: number; y: number } };

/** The preset drop zone under a native drop of a pack, if any: packs are installed there, not opened. */
export function presetDropZone({ paths, position }: Drop): Element | null {
  if (!position || !paths.some((p) => PACK_FILE.test(p))) return null;
  const at = document.elementFromPoint?.(position.x / devicePixelRatio, position.y / devicePixelRatio);
  return at?.closest('[data-drop="preset"]') ?? null;
}
