use super::*;

fn run(args: &[&str], cwd: &Path) -> Result<Box<Args>> {
    match parse(args.iter().map(|a| a.to_string()), cwd)? {
        Command::Run(args) => Ok(args),
        other => bail!("{other:?}"),
    }
}

#[test]
fn listener_flags_go_to_the_daemon_and_folders_are_opened() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("project")).unwrap();
    let args = run(
        &[
            "--local",
            "--port=3800",
            "--host",
            "0.0.0.0",
            "--allow-remote",
            "project",
            "nothing",
        ],
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        args.daemon_args,
        ["--port", "3800", "--host", "0.0.0.0", "--allow-remote"]
    );
    assert_eq!(args.folders.len(), 1);
    assert!(args.folders[0].ends_with("project"));
}

#[test]
fn bad_values_are_refused() {
    let cwd = Path::new("/");
    let message = |args: &[&str]| run(args, cwd).unwrap_err().to_string();
    assert_eq!(message(&["--port", "0"]), "Invalid port: 0");
    assert_eq!(message(&["--port", "70000"]), "Invalid port: 70000");
    assert_eq!(message(&["--host"]), "Missing value for --host.");
    assert_eq!(message(&["--nope"]), "unknown argument --nope");
}
