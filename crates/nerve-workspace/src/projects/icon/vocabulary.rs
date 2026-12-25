//! Word lists used to rank project icon candidates.

/// Directories never walked (dependency, build, VCS, cache and tool output).
pub const SKIPPED_DIRECTORIES: &[&str] = &[
    "node_modules", "bower_components", "jspm_packages", "vendor", "third_party", "dist", "build", "out", "target", "bin", "obj", "coverage", "cache", "tmp", "temp", "venv", "site-packages", "__pycache__", "pods", "deriveddata", "appdir", "storybook-static", "test-artifacts", "test-results", "playwright-report",
];

pub const VISIBLE_DOT_DIRECTORIES: &[&str] = &[
    ".github",
];

/// Directory names that suggest copies, samples or docs rather than the brand.
pub const PENALIZED_DIRECTORIES: &[&str] = &[
    "doc", "docs", "documentation", "example", "examples", "demo", "demos", "sample", "samples", "fixture", "fixtures", "__fixtures__", "test", "tests", "__tests__", "spec", "e2e", "stories", "storybook", "mocks", "__mocks__", "screenshots", "template", "templates", "external",
];

pub const BRAND_DIRECTORIES: &[&str] = &[
    "brand", "branding", "logo", "logos",
];

pub const ICON_DIRECTORIES: &[&str] = &[
    "icon", "icons", "favicon", "favicons",
];

/// Tokens that describe an icon rather than distinguishing a variant.
pub const NEUTRAL_TOKENS: &[&str] = &[
    "icon", "icons", "favicon", "logo", "logomark", "mark", "brand", "app", "apple", "touch", "precomposed", "android", "chrome", "mstile", "ic", "launcher", "main", "default", "primary", "color", "colour", "full", "square", "original", "hd", "hires", "transparent", "x",
];

/// Variant hints: UI states, monochrome glyphs, wordmarks and other assets.
pub const VARIANT_TOKENS: &[&str] = &[
    "symbolic", "tray", "menubar", "status", "active", "inactive", "disabled", "hover", "pressed", "selected", "mono", "monochrome", "outline", "outlined", "glyph", "mask", "maskable", "badge", "notification", "banner", "wordmark", "horizontal", "vertical", "text", "lockup", "email", "mail", "og", "social", "cover", "splash", "background", "bg", "placeholder", "sponsor", "small", "mini", "tiny", "foreground", "template", "close", "arrow", "chevron", "menu", "search", "loading", "spinner", "error", "warning", "success", "info", "user", "avatar", "profile", "preview", "screenshot",
];

pub const THEME_TOKENS: &[&str] = &[
    "dark", "light", "white", "black", "inverted", "alt",
];

/// Third-party marks that commonly ship inside projects as UI assets.
pub const THIRD_PARTY_TOKENS: &[&str] = &[
    "github", "gitlab", "bitbucket", "google", "microsoft", "twitter", "facebook", "linkedin", "youtube", "discord", "slack", "reddit", "instagram", "tiktok", "telegram", "whatsapp", "tmdb", "imdb", "react", "vue", "vite", "vitejs", "svelte", "angular", "next", "nextjs", "vercel", "nuxt", "netlify", "astro", "keycloak", "docker", "kubernetes", "npm", "stripe", "paypal", "aws", "azure", "firebase", "supabase", "openai", "anthropic", "claude", "gemini", "copilot", "codex", "qwen", "tailwind", "typescript", "javascript",
];

/// Scaffold placeholders that never represent the project itself.
pub const TEMPLATE_STEMS: &[&str] = &[
    "vite", "react", "svelte", "vue", "next", "vercel", "nuxt", "angular", "astro", "solid", "qwik", "remix", "tauri", "electron", "typescript", "javascript", "deno", "bun",
];

pub const PLAIN_ICON_STEMS: &[&str] = &[
    "icon", "favicon", "logo", "appicon", "appletouchicon",
];
