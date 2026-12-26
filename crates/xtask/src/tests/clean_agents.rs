use super::*;

fn file(path: &Path) {
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(path, "x").expect("file");
}

fn layout(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("clean-agents-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    for profile in [
        "agents/01/debug",
        "agents/02/wasm32/debug",
        "agents/03/debug",
    ] {
        file(&base.join(profile).join(".cargo-lock"));
        file(&base.join(profile).join("incremental/a"));
        file(&base.join(profile).join("build/b"));
    }
    file(&base.join("agents/01/proof/notes"));
    file(&base.join("outside/debug/.cargo-lock"));
    file(&base.join("outside/debug/incremental/keep"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(base.join("outside"), base.join("agents/link")).expect("link");
    base
}

fn options(stale_hours: u64) -> Options {
    Options {
        below: 10,
        stale: Duration::from_secs(stale_hours * 3600),
        dry_run: false,
    }
}

#[test]
fn enough_space_removes_nothing() {
    let base = layout("enough");
    clean(&base.join("agents"), &options(0), &mut || Ok(10)).expect("clean");
    assert!(base.join("agents/01/debug/incremental").exists());
    fs::remove_dir_all(base).expect("cleanup");
}

#[test]
fn incremental_goes_first_and_locked_or_foreign_folders_stay() {
    let base = layout("low");
    let building = File::open(base.join("agents/03/debug/.cargo-lock")).expect("lock");
    building.lock().expect("locked");
    clean(&base.join("agents"), &options(24), &mut || Ok(0)).expect("clean");
    assert!(!base.join("agents/01/debug/incremental").exists());
    assert!(!base.join("agents/02/wasm32/debug/incremental").exists());
    assert!(base.join("agents/01/debug/build/b").exists(), "not stale");
    assert!(
        base.join("agents/03/debug/incremental/a").exists(),
        "in use"
    );
    assert!(base.join("outside/debug/incremental/keep").exists());
    fs::remove_dir_all(base).expect("cleanup");
}

#[test]
fn stale_profiles_go_when_that_is_not_enough() {
    let base = layout("stale");
    clean(&base.join("agents"), &options(0), &mut || Ok(0)).expect("clean");
    assert!(!base.join("agents/01/debug").exists());
    assert!(!base.join("agents/02/wasm32/debug").exists());
    assert!(base.join("agents/01/proof/notes").exists(), "not Cargo's");
    assert!(base.join("outside/debug/incremental/keep").exists());
    fs::remove_dir_all(base).expect("cleanup");
}

#[test]
fn options_are_read() {
    let parsed = parse(&[
        "--below".to_owned(),
        "200".to_owned(),
        "--dry-run".to_owned(),
    ]);
    assert_eq!(parsed.expect("parsed").below, 200 * GB);
    assert!(parse(&["--below".to_owned()]).is_err());
}
