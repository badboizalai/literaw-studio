import { invertMat3, mapViewToMask, type Mat3 } from "../../canvas/maskOverlay";

type Point = [number, number];
type Position = "p0" | "p1" | "c";
type Radius = "rx" | "ry";
export type GeometryPatch = Partial<Record<Position, Point> & Record<Radius, number>>;

export type MaskGeometry =
  | { type: "linear"; p0: Point; p1: Point }
  | { type: "radial"; c: Point; rx: number; ry: number; angle_deg: number };

export function maskHandles(
  shape: MaskGeometry,
  oToV: readonly (number | null)[],
  [width, height]: Point,
) {
  const inverse = invertMat3(oToV);
  if (!inverse || width <= 0 || height <= 0) return [];
  const vToO: Mat3 = inverse;
  // invertMat3 validated all nine entries of oToV.
  const forward = oToV as Mat3;
  const handles: { field: Position | Radius; point: Point; patch: (view: Point) => GeometryPatch }[] = [];

  function add(field: Position | Radius, oriented: Point, patch: (point: Point) => GeometryPatch) {
    const point = mapViewToMask(forward, ...oriented);
    if (point) handles.push({
      field, point,
      patch: (view) => {
        const o = mapViewToMask(vToO, ...view);
        return o ? patch(o) : {};
      },
    });
  }

  if (shape.type === "linear") {
    for (const field of ["p0", "p1"] as const) add(field, shape[field], (point) => ({ [field]: point }));
  } else {
    const [x, y] = shape.c;
    const angle = shape.angle_deg * Math.PI / 180;
    const long = Math.max(width, height);
    add("c", shape.c, (point) => ({ c: point }));
    const axes: [Radius, number, number][] = [
      ["rx", Math.cos(angle), Math.sin(angle)],
      ["ry", -Math.sin(angle), Math.cos(angle)],
    ];
    for (const [field, dx, dy] of axes) {
      add(field, [x + dx * shape[field] * long / width, y + dy * shape[field] * long / height], ([u, v]) => {
        const radius = (dx * (u - x) * width + dy * (v - y) * height) / long;
        return { [field]: Math.min(2, Math.max(1 / long, radius)) };
      });
    }
  }
  return handles;
}
