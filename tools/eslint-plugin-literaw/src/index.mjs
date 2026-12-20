import { readFileSync } from "node:fs";

async function loadTsRule(relPath) {
  try {
    return (await import(relPath)).default;
  } catch (err) {
    if (err?.code !== "ERR_UNKNOWN_FILE_EXTENSION") throw err;
    const { default: ts } = await import("typescript");
    const url = new URL(relPath, import.meta.url);
    const { outputText } = ts.transpileModule(readFileSync(url, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2023 },
      fileName: url.href,
    });
    const encoded = Buffer.from(outputText).toString("base64");
    return (await import(`data:text/javascript;base64,${encoded}`)).default;
  }
}

export default {
  meta: { name: "eslint-plugin-literaw", version: "0.1.0" },
  rules: {
    "no-literal-ui-string": await loadTsRule("./rules/no-literal-ui-string.ts"),
    "require-help-key": await loadTsRule("./rules/require-help-key.ts"),
    "no-param-literal": await loadTsRule("./rules/no-param-literal.ts"),
  },
};
