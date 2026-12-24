// Keys on a curve point (REQ-U03-20). `Tab` between points is the browser's.

/** Arrows: levels to move (1/255 each). */
export type CurveKey = { dx: number; dy: number } | "insert" | "remove";

/** Null for a key the editor does not use. */
export function curveKey(key: string, shift: boolean): CurveKey | null {
  const n = shift ? 10 : 1;
  switch (key) {
    case "ArrowRight":
      return { dx: n, dy: 0 };
    case "ArrowLeft":
      return { dx: -n, dy: 0 };
    case "ArrowUp":
      return { dx: 0, dy: n };
    case "ArrowDown":
      return { dx: 0, dy: -n };
    case "Insert":
    case "+":
      return "insert";
    case "Delete":
    case "Backspace":
      return "remove";
    default:
      return null;
  }
}
