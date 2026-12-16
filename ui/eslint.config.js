import js from "@eslint/js";
import svelte from "eslint-plugin-svelte";
import svelteParser from "svelte-eslint-parser";
import tseslint from "typescript-eslint";
import globals from "globals";
import noLiteralUiStrings from "./eslint-rules/no-literal-ui-strings.js";

export default [
  { ignores: ["dist/**", "node_modules/**"] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  ...svelte.configs["flat/recommended"],
  {
    files: ["**/*.svelte"],
    languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
  },
  { languageOptions: { globals: { ...globals.browser, ...globals.node } } },
  {
    files: ["src/**/*.svelte"],
    plugins: { literaw: { rules: { "no-literal-ui-strings": noLiteralUiStrings } } },
    rules: { "literaw/no-literal-ui-strings": "error" },
  },
];
