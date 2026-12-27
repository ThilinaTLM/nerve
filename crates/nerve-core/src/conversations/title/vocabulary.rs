//! Word lists of the heuristic conversation title.

use std::sync::LazyLock;

pub(super) const EXTENSIONS: &str = "astro|bash|c|cc|conf|cpp|cs|css|csv|go|h|hpp|html|java|jpeg|jpg|js|json|jsx|kt|lock|log|lua|md|mdx|php|png|py|rb|rs|scss|sh|sql|svg|svelte|swift|toml|ts|tsx|txt|vue|webp|xml|yaml|yml";

pub(super) const IMAGE_EXTENSIONS: &str = "avif|bmp|gif|jpeg|jpg|png|svg|tiff|webp";

pub(super) static ACTIONS: LazyLock<String> = LazyLock::new(|| {
    [
        "add",
        "analyze",
        "audit",
        "build",
        "change",
        "check",
        "commit",
        "compare",
        "configure",
        "create",
        "debug",
        "deploy",
        "design",
        "disable",
        "document",
        "edit",
        "enable",
        "evaluate",
        "explain",
        "find",
        "fix",
        "generate",
        "implement",
        "improve",
        "inspect",
        "install",
        "investigate",
        "learn",
        "login",
        "make",
        "migrate",
        "open",
        "optimize",
        "push",
        "rebase",
        "refactor",
        "remove",
        "rename",
        "report",
        "research",
        "resolve",
        "review",
        "rewrite",
        "run",
        r"set\s+up",
        "show",
        "simplify",
        "stage",
        "test",
        "understand",
        "update",
        "upgrade",
        "use",
        "write",
    ]
    .join("|")
});
