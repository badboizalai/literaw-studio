// TC-UNIT-SHELL-010: theme and font scale swap root tokens without remounting.
import { cleanup, render } from "@testing-library/svelte";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import App from "../../src/App.svelte";
import { applyTheme } from "../../src/lib/shell/theme/apply";

const css = readFileSync(resolve("src/lib/shell/theme/tokens.css"), "utf8");
const block = (selector: string) => {
  const start = css.indexOf(`${selector} {`);
  expect(start).toBeGreaterThanOrEqual(0);
  return Object.fromEntries(
    [...css.slice(start, css.indexOf("}", start)).matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [
      m[1],
      m[2],
    ]),
  );
};
const luminance = (hex: string) =>
  [1, 3, 5]
    .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a: string, b: string) => {
  const [lo, hi] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (hi + 0.05) / (lo + 0.05);
};

afterEach(cleanup);

describe("theme", () => {
  it("TC-UNIT-SHELL-010 changes root tokens and keeps the mounted DOM", () => {
    const root = document.documentElement;
    render(App);
    const main = document.querySelector("main");
    expect(root.dataset.theme).toBe("dark");

    applyTheme("light", 1.5);
    expect(root.dataset.theme).toBe("light");
    expect(root.style.getPropertyValue("--font-scale")).toBe("1.5");
    expect(document.querySelector("main")).toBe(main);
  });

  it("TC-UNIT-SHELL-010 root font size follows the scale and auto follows the OS", () => {
    expect(css).toMatch(/font-size:\s*calc\(100% \* var\(--font-scale/);
    const auto = css.slice(css.indexOf("@media (prefers-color-scheme: light)"));
    expect(auto).toContain('[data-theme="auto"]');
    // the two copies of the light palette must not drift
    expect(block(':root[data-theme="auto"]')).toEqual(block(':root[data-theme="light"]'));
  });

  it("TC-UNIT-SHELL-010 text is >= 4.5:1 and the focus ring >= 3:1 in both themes", () => {
    for (const t of [block(":root"), block(':root[data-theme="light"]')]) {
      for (const bg of [t["--bg-app"], t["--bg-panel"]]) {
        expect(contrast(t["--text-primary"], bg)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(t["--text-secondary"], bg)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(t["--accent"], bg)).toBeGreaterThanOrEqual(3);
      }
    }
  });
});
