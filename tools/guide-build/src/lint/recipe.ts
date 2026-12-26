// GUIDE-RECIPE (SPEC-U06 REQ-U06-17, contracts/guide-recipe.schema.json).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

type Meta = { path: string; min: number | null; max: number | null; default: unknown };

const catalogs = Object.fromEntries(["raw", "rgb"].map((kind) => [kind, JSON.parse(
  readFileSync(new URL(`../../../../ui/tests/fixtures/param_catalog.${kind}.json`, import.meta.url), "utf8"),
) as Meta[]]));
const FIELDS = new Set(["id", "nameKey", "sourceKinds", "patch", "note"]);

const isObject = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);

const leaves = (patch: Record<string, unknown>, prefix = ""): [string, unknown][] =>
  Object.entries(patch).flatMap(([key, value]) =>
    isObject(value) ? leaves(value, `${prefix}/${key}`) : [[`${prefix}/${key}`, value]]);

function check(recipe: unknown, id: string, locales: [string, unknown][]): string[] {
  if (!isObject(recipe)) return ["công thức phải là object JSON"];
  const errors = Object.keys(recipe).filter((k) => !FIELDS.has(k)).map((k) => `thuộc tính không hợp lệ: ${k}`);
  const { nameKey, sourceKinds, patch, note } = recipe;
  if (recipe.id !== id || !/^[a-z][a-z0-9_]{2,47}$/.test(id)) errors.push(`id phải khớp tên tệp: ${id}`);
  if (nameKey !== `common.guide.recipe.${id}`) errors.push(`nameKey phải là common.guide.recipe.${id}`);
  for (const [locale, tree] of locales) {
    const names = (tree as { common?: { guide?: { recipe?: Record<string, unknown> } } }).common?.guide?.recipe;
    if (typeof names?.[id] !== "string") errors.push(`thiếu common.guide.recipe.${id} trong ${locale}.json`);
  }
  if (note !== undefined && note !== "starting_point") errors.push("note không hợp lệ");
  const kinds = Array.isArray(sourceKinds) ? sourceKinds : [];
  if (!kinds.length || new Set(kinds).size !== kinds.length || kinds.some((k) => k !== "raw" && k !== "rgb")) {
    errors.push("sourceKinds không hợp lệ");
  }
  if (!isObject(patch) || !Object.keys(patch).length) return [...errors, "patch phải là object không rỗng"];
  for (const [path, value] of leaves(patch)) {
    for (const kind of kinds) {
      const meta = catalogs[String(kind)]?.find((m) => m.path === path);
      if (!meta) errors.push(`path không có trong catalog ${kind}: ${path}`);
      else if (typeof value !== typeof meta.default ||
        (typeof value === "number" && (meta.min === null || meta.max === null || value < meta.min || value > meta.max))) {
        errors.push(`giá trị ngoài miền của ${path} (${kind}): ${JSON.stringify(value)}`);
      }
    }
  }
  return errors;
}

/** Checks every recipe file, then every `{recipe=id}` marker in the pages. */
export function lintRecipes(srcDir: string, localesDir: string): { file: string; line: number; message: string }[] {
  const out: { file: string; line: number; message: string }[] = [];
  const read = (path: string): unknown => JSON.parse(readFileSync(path, "utf8"));
  const locales = ["vi", "en"].filter((l) => existsSync(join(localesDir, `${l}.json`)))
    .map((l): [string, unknown] => [l, read(join(localesDir, `${l}.json`))]);
  const list = (dir: string, ext: string) =>
    existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith(ext)).sort() : [];

  const ids = new Set<string>();
  for (const name of list(join(srcDir, "recipes"), ".json")) {
    const id = name.slice(0, -5);
    ids.add(id);
    let messages: string[];
    try {
      messages = check(read(join(srcDir, "recipes", name)), id, locales);
    } catch (error) {
      messages = [`JSON không hợp lệ: ${(error as Error).message}`];
    }
    out.push(...messages.map((message) => ({ file: `recipes/${name}`, line: 1, message })));
  }
  for (const locale of ["vi", "en"]) {
    for (const name of list(join(srcDir, locale), ".md")) {
      readFileSync(join(srcDir, locale, name), "utf8").split("\n").forEach((text, i) => {
        const id = /\{recipe=([a-z0-9_]+)\}\s*$/.exec(text)?.[1];
        if (id && !ids.has(id)) {
          out.push({ file: `${locale}/${name}`, line: i + 1, message: `công thức không có tệp: ${id}` });
        }
      });
    }
  }
  return out;
}
