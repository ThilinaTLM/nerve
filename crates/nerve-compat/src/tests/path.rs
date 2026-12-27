use super::*;

#[test]
fn verbatim_paths_take_the_usual_form_at_every_length() {
    let deep = vec!["segment"; 60].join(r"\");
    for (verbatim, usual) in [
        (r"\\?\C:\", r"C:\"),
        (r"\\?\c:\project\a.rs", r"c:\project\a.rs"),
        (r"\\?\UNC\server\share", r"\\server\share"),
        (r"\\?\UNC\server\share\project", r"\\server\share\project"),
        (r"\\?\C:\console\com10\.aux", r"C:\console\com10\.aux"),
    ] {
        assert_eq!(without_verbatim(verbatim).as_deref(), Some(usual));
    }
    assert_eq!(
        without_verbatim(&format!(r"\\?\C:\{deep}")),
        Some(format!(r"C:\{deep}"))
    );
}

#[test]
fn paths_that_need_the_prefix_keep_it() {
    for path in [
        r"C:\project",
        r"\\server\share",
        r"\\?\Volume{0b1c}\x",
        r"\\?\UNC\server",
        r"\\?\C:\aux\file",
        r"\\?\C:\a\Com1.txt",
        r"\\?\UNC\server\share\trailing.",
        r"\\?\C:\a\..\b",
    ] {
        assert_eq!(without_verbatim(path), None, "{path}");
    }
}

#[cfg(windows)]
#[test]
fn a_deep_real_path_stays_inside_its_real_root() {
    let root = std::env::temp_dir().join(format!("nerve-compat-path-{}", std::process::id()));
    let deep = (0..30).fold(root.clone(), |path, _| path.join("segment-of-a-deep-tree"));
    std::fs::create_dir_all(&deep).unwrap();
    let root_real = realpath(&root).unwrap();
    let real = realpath(&deep).unwrap();
    assert!(real.starts_with(&root_real), "{real:?} {root_real:?}");
    assert!(!real.to_str().unwrap().starts_with(r"\\?\"));
    std::fs::remove_dir_all(root).unwrap();
}
