import eslint from "@eslint/js";
import globals from "globals";
import svelte from "eslint-plugin-svelte";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: [
      "**/node_modules/**",
      "**/dist/**",
      "**/.svelte-kit/**",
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
      "packages/extension-sdk/templates/**",
      // Examples are built and run by the SDK tests (test/credential-examples.test.ts).
      "packages/extension-sdk/examples/**",
      // Local git worktrees are separate checkouts with their own tsconfigs;
      // linting them from the root corrupts type-aware rule resolution.
      ".worktrees/**",
      "packages/website/.screenshots/**",
      // Local mock-only prototypes are intentionally outside CI validation.
      "packages/workbench-app/src/lib/app/design-lab/wireframes/**",
      "packages/desktop-shell/build/**",
      "packages/desktop-shell/release/**",
      "release/**",
    ],
  },
  eslint.configs.recommended,
  ...tseslint.configs.recommended,
  ...svelte.configs.recommended,
  ...svelte.configs.prettier,
  {
    // Browser environment for app and component UI source trees.
    files: [
      "crates/nerve-web/**/*.js",
      "packages/workbench-app/src/**",
      "packages/ui-kit/src/**",
      "packages/website/src/**",
    ],
    languageOptions: {
      globals: { ...globals.browser, GPUAdapter: "readonly" },
    },
  },
  {
    // Node environment for servers, tooling, scripts, and configs. The UI
    // source trees are excluded so accidental process/window cross-use is
    // flagged instead of silently merged.
    files: ["**/*.{js,mjs,cjs,ts,tsx,mts,cts}"],
    ignores: [
      "crates/nerve-web/**/*.js",
      "packages/workbench-app/src/**",
      "packages/ui-kit/src/**",
      "packages/website/src/**",
    ],
    languageOptions: {
      globals: globals.node,
    },
  },
  {
    files: ["**/*.svelte", "**/*.svelte.ts", "**/*.svelte.js"],
    languageOptions: {
      parserOptions: {
        parser: tseslint.parser,
        extraFileExtensions: [".svelte"],
      },
    },
  },
  {
    files: [
      "packages/{contracts,protocol,harness,tools,workbench-server}/src/**/*.ts",
    ],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
    rules: {
      "@typescript-eslint/await-thenable": "error",
      "@typescript-eslint/no-floating-promises": "error",
      "@typescript-eslint/no-misused-promises": "error",
      "@typescript-eslint/no-unnecessary-type-assertion": "error",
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
