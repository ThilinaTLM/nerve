use super::*;
use crate::fake_projects::FakeProjects;

fn write(root: &Path, path: &str, contents: impl AsRef<[u8]>) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

/// A PNG signature and a label: not decodable, so it is served as it is.
fn png(label: &str) -> Vec<u8> {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(label.as_bytes());
    bytes
}

/// With an IHDR header, so that the size is readable.
fn sized_png(label: &str, side: u32) -> Vec<u8> {
    let mut bytes = png("");
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(label.as_bytes());
    bytes
}

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (path, contents) in files {
        write(root.path(), path, contents);
    }
    root
}

fn icons(root: &Path) -> ProjectIcons {
    ProjectIcons::new(FakeProjects::new(&[("p", root)]))
}

async fn found(root: &Path) -> Option<Vec<u8>> {
    let icon = icons(root).get("p").await.unwrap();
    icon.map(|icon| icon.bytes.clone())
}

#[tokio::test]
async fn the_best_manifest_icon_wins_over_conventional_files() {
    let manifest = br#"{"icons":[
        {"src":"/icons/mask.png","sizes":"512x512","purpose":"maskable"},
        {"src":"/icons/small.png","sizes":"64x64","purpose":"any"},
        {"src":"/icons/large.png","sizes":"192x192","purpose":"any"}]}"#;
    let root = project(&[
        ("public/manifest.webmanifest", manifest),
        ("public/icons/mask.png", &png("mask")),
        ("public/icons/small.png", &png("small")),
        ("public/icons/large.png", &png("large")),
        ("favicon.svg", b"<svg></svg>"),
    ]);
    let icon = icons(root.path()).get("p").await.unwrap().unwrap();
    assert_eq!(icon.bytes, png("large"));
    assert_eq!(icon.mime_type, "image/png");
    assert_eq!(icon.etag.len(), 26);
}

#[tokio::test]
async fn names_ignore_case_and_invalid_candidates_are_passed_over() {
    let root = project(&[
        ("app/apple-touch-icon.svg", b"not-an-image"),
        ("public/FAVICON.SVG", b"<svg>svg-icon</svg>"),
    ]);
    let large = vec![0; 2 * 1024 * 1024 + 1];
    write(root.path(), "app/icon.png", large);
    assert_eq!(found(root.path()).await.unwrap(), b"<svg>svg-icon</svg>");
}

#[tokio::test]
async fn branded_icons_of_nested_apps_are_found() {
    let root = project(&[(
        "packages/client/public/acme-logo-dark.svg",
        b"<svg>nested-logo</svg>",
    )]);
    assert_eq!(found(root.path()).await.unwrap(), b"<svg>nested-logo</svg>");
}

#[tokio::test]
async fn dependency_build_and_test_output_and_deep_folders_are_not_walked() {
    let root = project(&[
        ("node_modules/icon.png", &png("dependency")),
        ("dist/favicon.png", &png("build")),
        ("test-artifacts/logo.png", &png("test-output")),
        ("dist-e2e/favicon.png", &png("e2e-build")),
        (".venv/lib/logo.png", &png("hidden")),
        ("one/two/three/four/five/six/logo.png", &png("too-deep")),
    ]);
    assert_eq!(found(root.path()).await, None);
}

#[tokio::test]
async fn a_pinned_icon_wins_over_discovery() {
    let root = project(&[
        (".nerve/icon.png", &png("pinned")),
        (
            "public/manifest.webmanifest",
            br#"{"icons":[{"src":"/icon.png","sizes":"512x512"}]}"#,
        ),
        ("public/icon.png", &png("manifest")),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), png("pinned"));
}

#[tokio::test]
async fn html_links_are_followed_and_scaffold_placeholders_vetoed() {
    let root = project(&[
        (
            "web/index.html",
            br#"<link rel="icon" type="image/svg+xml" href="/brand.svg?v=2">"#,
        ),
        ("web/public/brand.svg", b"<svg>declared</svg>"),
        ("logo.png", &png("guessed")),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), b"<svg>declared</svg>");
    let scaffold = project(&[
        ("index.html", br#"<link rel="icon" href="/vite.svg">"#),
        ("public/vite.svg", b"<svg>vite</svg>"),
    ]);
    assert_eq!(found(scaffold.path()).await, None);
}

#[tokio::test]
async fn icons_of_apps_embedded_in_a_web_root_are_ignored() {
    let root = project(&[
        (
            "web/src/app.html",
            br#"<link rel="icon" href="%sveltekit.assets%/favicon.svg">"#,
        ),
        ("web/static/favicon.svg", b"<svg>own</svg>"),
        (
            "web/static/drawio/index.html",
            br#"<link rel="apple-touch-icon" href="images/apple-touch-icon.png">"#,
        ),
        (
            "web/static/drawio/images/apple-touch-icon.png",
            &sized_png("embedded", 180),
        ),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), b"<svg>own</svg>");
}

#[tokio::test]
async fn git_ignored_icons_are_skipped() {
    let root = project(&[
        (".gitignore", b"vendor-kit/\n"),
        ("vendor-kit/favicon.svg", b"<svg>vendored</svg>"),
    ]);
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(found(root.path()).await, None);
}

#[tokio::test]
async fn extension_icon_maps_prefer_the_largest_size() {
    let root = project(&[
        (
            "extension/manifest.json",
            br#"{"icons":{"16":"icons/icon16.png","128":"icons/icon128.png"}}"#,
        ),
        ("extension/icons/icon16.png", &sized_png("16", 16)),
        ("extension/icons/icon128.png", &sized_png("128", 128)),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), sized_png("128", 128));
}

#[tokio::test]
async fn desktop_entry_names_resolve_to_the_plain_branded_variant() {
    let root = project(&[
        (
            "packaging/linux/dev.example.kinema.desktop",
            b"[Desktop Entry]\nName=Kinema\nIcon=dev.example.kinema\n",
        ),
        (
            "crates/desktop/assets/brand/dev.example.kinema.svg",
            b"<svg>app</svg>",
        ),
        (
            "crates/desktop/assets/brand/dev.example.kinema-16.svg",
            b"<svg>16</svg>",
        ),
        (
            "crates/desktop/assets/brand/dev.example.kinema-symbolic.svg",
            b"<svg>s</svg>",
        ),
        ("crates/desktop/assets/tmdb-logo.svg", b"<svg>3p</svg>"),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), b"<svg>app</svg>");
}

#[tokio::test]
async fn undeclared_files_rank_by_project_name_variant_and_shape() {
    let named = br#"<svg viewBox="0 0 64 64"></svg>"#;
    let root = project(&[
        ("Cargo.toml", b"[package]\nname = \"plantview\"\n"),
        ("src/main/resources/icons/plantview.svg", named),
        (
            "assets/logo.svg",
            br#"<svg viewBox="0 0 400 100">wordmark</svg>"#,
        ),
        ("assets/github-logo.svg", b"<svg>github</svg>"),
        ("docs/favicon.png", &png("docs")),
    ]);
    assert_eq!(found(root.path()).await.unwrap(), named);
}

#[cfg(unix)]
#[tokio::test]
async fn manifest_icons_that_leave_through_a_link_are_refused() {
    let outside = project(&[("icon.png", &png("outside"))]);
    let root = project(&[(
        "manifest.webmanifest",
        br#"{"icons":[{"src":"public/icon.png","sizes":"128x128"}]}"#,
    )]);
    std::os::unix::fs::symlink(outside.path(), root.path().join("public")).unwrap();
    assert_eq!(found(root.path()).await, None);
}

#[tokio::test]
async fn hits_and_misses_are_cached() {
    let hit = project(&[("icon.png", &png("cached"))]);
    let miss = project(&[]);
    let icons = ProjectIcons::new(FakeProjects::new(&[
        ("hit", hit.path()),
        ("miss", miss.path()),
    ]));
    let (first, second) = tokio::join!(icons.get("hit"), icons.get("hit"));
    let first = first.unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &second.unwrap().unwrap()));
    std::fs::remove_file(hit.path().join("icon.png")).unwrap();
    assert_eq!(icons.get("hit").await.unwrap().unwrap().etag, first.etag);
    assert!(icons.get("miss").await.unwrap().is_none());
    write(miss.path(), "logo.png", png("appeared"));
    assert!(icons.get("miss").await.unwrap().is_none());
    icons.get("unknown").await.unwrap_err();
}
