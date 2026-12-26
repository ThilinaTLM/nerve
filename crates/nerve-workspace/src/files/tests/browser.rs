use super::*;

#[test]
fn hidden_folders_follow_the_platform() {
    let hidden = |path: &str, platform: &str, home: &str| {
        is_hidden_directory(Path::new(path), platform, Path::new(home))
    };
    for platform in ["linux", "macos"] {
        assert!(hidden("/tmp/.config", platform, "/home/ada"));
    }
    assert!(hidden("/Users/ada/Library", "macos", "/Users/ada"));
    assert!(!hidden("/work/Library", "macos", "/Users/ada"));
    assert!(!hidden("/home/ada/Library", "linux", "/home/ada"));
}

#[test]
fn names_that_are_no_single_segment_are_refused() {
    let refused = |name: &str, platform: &str| {
        validate_directory_name(name, platform)
            .is_err_and(|error| error.code == "INVALID_DIRECTORY_NAME")
    };
    for platform in ["linux", "macos", "windows"] {
        for name in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            assert!(refused(name, platform), "{name:?} {platform}");
        }
        for name in ["My project", ".config", "项目", "CONSOLE", "COM10"] {
            assert!(!refused(name, platform), "{name:?} {platform}");
        }
    }
    for name in [
        "CON",
        "con.txt",
        "NUL",
        "PRN",
        "aux",
        "COM1",
        "LPT9.log",
        "COM¹",
        "LPT².txt",
        "a:b",
        "a?b",
        "a\"b",
        "a<b",
        "a>b",
        "a|b",
        "a*b",
        "a\u{1f}b",
        "trailing.",
        "trailing ",
    ] {
        assert!(refused(name, "windows"), "{name:?}");
    }
    for name in ["con", "a:b", "trailing.", "COM0"] {
        assert!(!refused(name, "linux"), "{name:?}");
    }
}

#[tokio::test]
async fn folders_are_created_under_an_existing_parent_only() {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path().to_string_lossy().into_owned();
    let made = create_directory(parent.clone(), "New project".into())
        .await
        .unwrap();
    assert!(Path::new(&made.path).is_dir());
    std::fs::write(root.path().join("file"), "keep").unwrap();
    let join = |name: &str| root.path().join(name).to_string_lossy().into_owned();
    let cases = [
        (parent.clone(), "New project", "DIRECTORY_EXISTS"),
        (parent.clone(), "file", "DIRECTORY_EXISTS"),
        ("relative".into(), "name", "INVALID_DIRECTORY_PARENT"),
        (join("missing"), "name", "DIRECTORY_PARENT_NOT_FOUND"),
        (join("file"), "name", "INVALID_DIRECTORY_PARENT"),
        (parent.clone(), "../escape", "INVALID_DIRECTORY_NAME"),
    ];
    for (parent, name, code) in cases {
        let error = create_directory(parent, name.into()).await.unwrap_err();
        assert_eq!(error.code, code, "{name}");
    }
}

#[tokio::test]
async fn folder_listings_report_signals_and_hide_dot_folders() {
    let root = tempfile::tempdir().unwrap();
    for name in ["visible", ".hidden", ".git"] {
        std::fs::create_dir(root.path().join(name)).unwrap();
    }
    std::fs::write(root.path().join("package.json"), "{}").unwrap();
    let path = root.path().to_string_lossy().into_owned();
    let listed = |hidden| {
        let path = path.clone();
        async move {
            let listing = directory_listing(Some(path), hidden).await.unwrap();
            serde_json::to_value(listing).unwrap()
        }
    };
    let names = |listing: &Value| -> Vec<String> {
        let entries = listing["entries"].as_array().unwrap();
        entries
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let visible = listed(false).await;
    assert_eq!(names(&visible), ["visible"]);
    assert_eq!(visible["signals"], json!(["git", "package"]));
    assert_eq!(names(&listed(true).await), [".git", ".hidden", "visible"]);
}
