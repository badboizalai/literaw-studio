import js from "@eslint/js";
import svelte from "eslint-plugin-svelte";
import svelteParser from "svelte-eslint-parser";
import tseslint from "typescript-eslint";
import globals from "globals";
import literaw from "../tools/eslint-plugin-literaw/src/index.mjs";

export default [
  { ignores: ["dist/**", "node_modules/**", ".i18n-build/**"] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  ...svelte.configs["flat/recommended"],
  {
    files: ["**/*.svelte", "**/*.svelte.ts"],
    languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
  },
  { languageOptions: { globals: { ...globals.browser, ...globals.node } } },
  {
    files: ["src/**/*.{svelte,ts}"],
    ignores: ["**/*.test.*", "**/*.spec.*", "**/*.stories.*", "src/lib/i18n/keys.gen.ts"],
    plugins: { literaw },
    rules: {
      "literaw/no-literal-ui-string": "error",
      "literaw/require-help-key": "error",
    },
  },
  {
    files: ["src/lib/develop/**/*.{svelte,ts}"],
    ignores: ["**/*.test.*", "**/*.spec.*", "**/*.stories.*"],
    plugins: { literaw },
    rules: { "literaw/no-param-literal": "error" },
  },
];
