import js from "@eslint/js";
import pluginVue from "eslint-plugin-vue";
import vueParser from "vue-eslint-parser";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: ["dist/**", "node_modules/**", "src-tauri/**", "test/shots/**"],
  },
  js.configs.recommended,
  ...pluginVue.configs["flat/recommended"],
  // Node test scripts: allow globals like process/console without pulling
  // in a full globals dependency.
  {
    files: ["test/**/*.mjs"],
    languageOptions: {
      globals: {
        process: "readonly",
        console: "readonly",
        fetch: "readonly",
        WebSocket: "readonly",
        Buffer: "readonly",
        setTimeout: "readonly",
        clearTimeout: "readonly",
        setInterval: "readonly",
        clearInterval: "readonly",
        URL: "readonly",
        AbortController: "readonly",
      },
    },
    rules: {
      "@typescript-eslint/no-unused-vars": "off",
    },
  },
  ...tseslint.configs.recommended,
  {
    files: ["**/*.vue"],
    // vue-eslint-parser parses the SFC; the TS parser only sees <script>.
    languageOptions: {
      parser: vueParser,
      parserOptions: {
        parser: tseslint.parser,
      },
    },
    rules: {
      // TypeScript already resolves identifiers/types; no-undef would flag
      // browser globals (window, HTMLElement) that vue-tsc knows about.
      "no-undef": "off",
      // Formatting is not enforced; vue-tsc covers types.
      "vue/max-attributes-per-line": "off",
      "vue/singleline-html-element-content-newline": "off",
      "vue/html-self-closing": "off",
      "vue/html-indent": "off",
      "vue/html-closing-bracket-newline": "off",
      "vue/attributes-order": "off",
      "vue/order-in-components": "off",
      "vue/multi-word-component-names": "off",
    },
  },
  {
    files: ["**/*.ts"],
    rules:
      {
        // TypeScript resolves identifiers itself; no-undef is redundant and
        // flags browser globals (window, HTMLElement) as undefined.
        "no-undef": "off",
        // The project deliberately uses `any` at the Tauri invoke boundary
        // in a few places; type-checking already runs via vue-tsc.
        "@typescript-eslint/no-explicit-any": "off",
        // Unused vars that start with `_` are intentional.
        "@typescript-eslint/no-unused-vars": [
          "error",
          { argsIgnorePattern: "^_", varsIgnorePattern: "^_" },
        ],
      },
  },
);
