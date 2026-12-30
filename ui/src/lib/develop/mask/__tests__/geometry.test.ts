import { expect, it } from "vitest";
import { maskHandles } from "../geometry";

// TC-E2E-MASK-002 — geometry behind the keyboard handle, with a nonidentity O -> V map.
it("maps a 10-pixel move in V back to the original radial center in O", () => {
  const handles = maskHandles(
    { type: "radial", c: [0.4, 0.5], rx: 0.2, ry: 0.1, angle_deg: 0 },
    [2, 0, -0.5, 0, 1, 0, 0, 0, 1], [1000, 500],
  );
  expect(handles[0].point[0]).toBeCloseTo(0.3);
  expect(handles[0].patch([0.31, 0.5]).c?.[0]).toBeCloseTo(0.405);
});

it("uses isotropic O pixels for rotated radial axes on a wide image", () => {
  const handles = maskHandles(
    { type: "radial", c: [0.5, 0.5], rx: 0.1, ry: 0.05, angle_deg: 90 },
    [1, 0, 0, 0, 1, 0, 0, 0, 1], [1000, 500],
  );
  expect(handles[1].point[1]).toBeCloseTo(0.7);
  expect(handles[1].patch([0.5, 0.8]).rx).toBeCloseTo(0.15);
  expect(handles[2].point[0]).toBeCloseTo(0.45);
  expect(handles[2].patch([0.4, 0.5]).ry).toBeCloseTo(0.1);
});
