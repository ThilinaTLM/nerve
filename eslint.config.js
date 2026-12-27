import eslint from "@eslint/js";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: [
      "**/node_modules/**",
      "**/dist/**",
      "**/.astro/**",
      "**/.vite/**",
      // Gitignored runtime data and generated captures are not source code.
      "data/**",
      ".nerve/{scratch,tmp,worktrees}/**",
      "target/**",
      // Generated bundles of the Rust tools.
      "crates/nerve-tools/assets/**",
      "crates/nerve-tools/compat/vendor/**",
      // Extension project templates are checked by `nerve-ext check` on a scaffold (SDK e2e).
      "js/extension-sdk/templates/**",
      // Examples are built and run by the SDK tests (test/credential-examples.test.ts).
      "js/extension-sdk/examples/**",
      // Local git worktrees are separate checkouts with their own tsconfigs.
      ".worktrees/**",
    ],
  },
  eslint.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ["crates/nerve-web/**/*.js", "website/src/**"],
    languageOptions: {
      globals: { ...globals.browser, GPUAdapter: "readonly" },
    },
  },
  {
    // Node environment for tooling, scripts and configs. The browser sources are
    // excluded so accidental process/window cross-use is flagged.
    files: ["**/*.{js,mjs,cjs,ts,tsx,mts,cts}"],
    ignores: ["crates/nerve-web/**/*.js", "website/src/**"],
    languageOptions: {
      globals: globals.node,
    },
  },
  {
    files: ["**/*.ts", "**/*.tsx", "**/*.mts", "**/*.cts"],
    rules: {
      "max-lines": [
        "error",
        {
          max: 800,
          skipBlankLines: false,
          skipComments: false,
        },
      ],
    },
  },
);
