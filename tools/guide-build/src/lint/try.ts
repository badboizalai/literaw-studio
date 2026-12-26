import { readFileSync } from "node:fs";
import manifest from "../../../../ui/src/lib/develop/catalog/manifest.develop.json" with { type: "json" };

const keys = new Set<string>();
const paths = new Set<string>();
for (const panel of manifest.panels) {
  keys.add(panel.toolKey);
  for (const group of panel.groups) {
    for (const item of group.items) {
      if ("toolKey" in item && item.toolKey) keys.add(item.toolKey);
      if ("path" in item && item.path) paths.add(item.path);
      if ("paths" in item) for (const path of item.paths ?? []) paths.add(path);
    }
  }
}
for (const source of ["raw", "rgb"]) {
  const url = new URL(`../../../../ui/tests/fixtures/param_catalog.${source}.json`, import.meta.url);
  const catalog = JSON.parse(readFileSync(url, "utf8")) as { path: string; i18n: string | null }[];
  for (const { path, i18n } of catalog) {
    if (i18n && paths.has(path)) keys.add(i18n);
  }
}

export function lintTry(key: string): string | undefined {
  if (!keys.has(key)) return `khóa Dùng thử không có trong manifest Develop: ${key}`;
}
