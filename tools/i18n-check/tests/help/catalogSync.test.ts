// T-U05-09: HELP-CATALOG-SYNC and the generator behind `pnpm help:catalog` (SPEC-U05 REQ-U05-02, AC-U05-02).
// TC-UNIT-HELP-002
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CATALOG, generateCatalog, renderCatalog } from "../../../help-catalog/render.ts";
import { helpCatalogSync } from "../../src/rules/help/catalogSync.ts";

const leaf = (label: string, short: string) => ({
  label,
  tooltip_short: short,
  tooltip_long: "Dùng '{'name'}' | dòng 1\ndòng 2",
  guide_anchor: "03-co-ban#tong",
});
const tree = (short: string) => ({
  edit: { basic: { highlights: leaf("Vùng sáng", short), shadows: leaf("Vùng tối", "Mở vùng tối.") } },
});
const render = (short = "Kéo vùng sáng.") =>
  renderCatalog({
    vi: tree(short),
    en: tree("English short."),
    notes: { "*": "Ghi chú chung.", "edit.basic.shadows": "Trend 2026." },
    media: new Set(["edit.basic.shadows"]),
  });
const changedLines = (a: string, b: string) => b.split("\n").filter((l) => !a.split("\n").includes(l));

describe("renderCatalog", () => {
  it("writes one row per tool-leaf, grouped by module, with notes and media", () => {
    const out = render();
    expect(out).toContain("> Ghi chú chung.");
    expect(out).toContain("## edit.basic\n");
    expect(out).toContain(
      "| `edit.basic.shadows` | Vùng tối | Mở vùng tối. | Dùng {name} \\| dòng 1<br>dòng 2 | Vùng tối | Mở vùng tối. | Dùng {name} \\| dòng 1<br>dòng 2 | `03-co-ban#tong` | ✓ | Trend 2026. |",
    );
  });
  it("changes only the line of the edited key", () => {
    const diff = changedLines(render(), render("Chữ mới."));
    expect(diff).toHaveLength(1);
    expect(diff[0]).toContain("`edit.basic.highlights`");
  });
});

describe("HELP-CATALOG-SYNC", () => {
  it("passes when equal, ignoring CRLF", () => {
    expect(helpCatalogSync(render().replaceAll("\n", "\r\n"), render())).toEqual([]);
  });
  it("names the key that is out of date", () => {
    const [d, ...rest] = helpCatalogSync(render(), render("Chữ mới."));
    expect(rest).toEqual([]);
    expect(d).toMatchObject({ code: "HELP-CATALOG-SYNC", level: "error", file: CATALOG });
    expect(d.message).toContain("edit.basic.highlights");
    expect(d.message).not.toContain("shadows");
  });
  it("fails on a hand edit outside the rows", () => {
    expect(helpCatalogSync(`${render()}thêm\n`, render())).toHaveLength(1);
  });
  it("the committed catalog is in sync (run `pnpm help:catalog`)", () => {
    const root = new URL("../../../../", import.meta.url).pathname;
    expect(helpCatalogSync(readFileSync(root + CATALOG, "utf8"), generateCatalog(root))).toEqual([]);
  });
});
