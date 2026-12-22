import { arrow, autoUpdate, computePosition, flip, offset, shift } from "@floating-ui/dom";

/** Controls in the right-hand panel open leftwards so the photo stays visible (UX §3). */
export const preferredPlacement = (rect: { left: number; width: number }, viewportWidth: number) =>
  rect.left + rect.width / 2 > viewportWidth / 2 ? "left" : "right";

/** Keeps `floating` next to `anchor` until the returned cleanup runs. */
export function place(anchor: HTMLElement, floating: HTMLElement, pointer: HTMLElement) {
  const placement = preferredPlacement(anchor.getBoundingClientRect(), window.innerWidth);
  return autoUpdate(anchor, floating, async () => {
    const pos = await computePosition(anchor, floating, {
      placement,
      strategy: "fixed",
      middleware: [
        offset(8),
        flip({ fallbackPlacements: [placement === "left" ? "right" : "left", "top", "bottom"] }),
        shift({ padding: 8 }),
        arrow({ element: pointer }),
      ],
    });
    Object.assign(floating.style, { left: `${pos.x}px`, top: `${pos.y}px` });
    const side = pos.placement.split("-")[0] as "top" | "right" | "bottom" | "left";
    const edge = { top: "bottom", right: "left", bottom: "top", left: "right" }[side];
    const { x, y } = pos.middlewareData.arrow ?? {};
    Object.assign(pointer.style, {
      left: x === undefined ? "" : `${x}px`,
      top: y === undefined ? "" : `${y}px`,
      right: "",
      bottom: "",
      [edge]: "-4px",
    });
  });
}
