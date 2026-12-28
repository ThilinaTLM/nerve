use nerve_compat::path::RealPath as _;
use std::path::Path;
use std::sync::Mutex;

use nerve_contracts::{OpenProjectInEditorRequest, OpenProjectInTerminalRequest};
use serde_json::{Value, json};

use super::*;
use crate::fake_projects::FakeProjects;

#[cfg(unix)]
#[tokio::test]
async fn launch_targets_stay_inside_the_project() {
    let parent = tempfile::tempdir().unwrap();
    let parent = parent.path().realpath().unwrap();
    let (root, outside) = (parent.join("project"), parent.join("outside"));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(root.join("src/main.ts"), "").unwrap();
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("escape")).unwrap();

    let target = |path: Option<&'static str>| launch_target(root.clone(), path);
    assert_eq!(target(None).await.unwrap(), root);
    assert_eq!(
        target(Some("src/main.ts")).await.unwrap(),
        root.join("src/main.ts")
    );
    for path in ["../outside", "/tmp/file", "src//file", "missing"] {
        assert!(target(Some(path)).await.is_err(), "{path}");
    }
    let error = target(Some("escape")).await.unwrap_err();
    assert!(error.message.contains("escapes the project root"));
}

type Launches = Arc<Mutex<Vec<Launch>>>;

/// A computer that has `installed` and records what is started.
fn system(os: &'static str, installed: &'static [&'static str], fails: bool) -> (System, Launches) {
    let launches = Launches::default();
    let started = launches.clone();
    let system = System {
        os,
        find: Arc::new(move |command| {
            installed
                .contains(&command)
                .then(|| Path::new("/bin").join(command))
        }),
        start: Arc::new(move |launch| {
            started.lock().unwrap().push(launch);
            if fails {
                Err("spawn failed".into())
            } else {
                Ok(())
            }
        }),
    };
    (system, launches)
}

fn workspace() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().realpath().unwrap();
    std::fs::create_dir(path.join("src")).unwrap();
    std::fs::write(path.join("src/main file.ts"), "").unwrap();
    (root, path)
}

fn editor(editor: &str, path: Option<&str>) -> OpenProjectInEditorRequest {
    serde_json::from_value(json!({ "editor": editor, "path": path })).unwrap()
}

fn terminal(path: Option<&str>) -> OpenProjectInTerminalRequest {
    serde_json::from_value(json!({ "path": path })).unwrap()
}

fn wire(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

#[tokio::test]
async fn a_located_editor_is_reported_and_launched_at_the_target() {
    let (_temp, root) = workspace();
    let (system, launches) = system("linux", &["code"], false);
    let editors = ProjectEditors::on(FakeProjects::new(&[("p", &root)]), system);
    let statuses = wire(editors.refresh().await);
    assert_eq!(
        statuses["vscode"],
        json!({ "available": true, "source": "path", "executable": wire(Path::new("/bin").join("code")) }),
    );
    assert_eq!(statuses["zed"]["available"], false);
    assert_eq!(statuses["zed"]["error"], "Zed launcher not found.");
    editors
        .open_project("p", editor("vscode", None))
        .await
        .unwrap();
    let opened = editors
        .open_project("p", editor("vscode", Some("src/main file.ts")))
        .await
        .unwrap();
    let target = root.join("src").join("main file.ts");
    assert_eq!(opened.path, target.to_string_lossy());
    let launched: Vec<_> = launches
        .lock()
        .unwrap()
        .iter()
        .map(|l| l.args.clone())
        .collect();
    assert_eq!(
        launched,
        [
            vec![root.to_string_lossy().into_owned()],
            vec![target.to_string_lossy().into_owned()],
        ]
    );
    let missing = editors.open_project("p", editor("zed", None)).await;
    assert_eq!(missing.unwrap_err().code, "EDITOR_NOT_AVAILABLE");
}

#[tokio::test]
async fn a_launch_that_fails_is_reported_as_such() {
    let (_temp, root) = workspace();
    let projects = FakeProjects::new(&[("p", &root)]);
    let (system, _) = system("linux", &["zed", "xterm"], true);
    let editors = ProjectEditors::on(projects.clone(), system.clone());
    let error = editors.open_project("p", editor("zed", None)).await;
    let error = error.unwrap_err();
    assert_eq!(
        (error.status, error.code.as_str()),
        (500, "EDITOR_OPEN_FAILED")
    );
    assert_eq!(error.message, "spawn failed");
    let terminals = ProjectTerminals::on(projects, system);
    let error = terminals.open_project("p", terminal(None)).await;
    assert_eq!(error.unwrap_err().code, "TERMINAL_OPEN_FAILED");
}

#[tokio::test]
async fn each_platform_has_its_terminal_launch() {
    let (_temp, root) = workspace();
    let src = root.join("src");
    let open = |os, installed| {
        let projects = FakeProjects::new(&[("p", &root)]);
        async move {
            let (system, launches) = system(os, installed, false);
            let terminals = ProjectTerminals::on(projects, system);
            let opened = terminals.open_project("p", terminal(Some("src"))).await;
            let launch = launches.lock().unwrap().pop();
            (opened, launch, wire(terminals.status_snapshot()))
        }
    };
    let (opened, launch, status) = open("linux", &["konsole", "xterm"]).await;
    assert_eq!(opened.unwrap().dir, src.to_string_lossy());
    let launch = launch.unwrap();
    assert_eq!(launch.program, Path::new("/bin").join("konsole"));
    assert!(launch.args.is_empty() && !launch.console);
    assert_eq!(launch.directory.as_deref(), Some(src.as_path()));
    assert_eq!(status["source"], "known_path");

    let (_, _, status) = open("linux", &["x-terminal-emulator"]).await;
    assert_eq!(status["source"], "path");

    let (_, launch, status) = open("macos", &["/usr/bin/open"]).await;
    let arguments = ["-a", "Terminal", &src.to_string_lossy()].map(str::to_owned);
    assert_eq!(launch.unwrap().args, arguments);
    assert_eq!(status["source"], "system");

    let (_, launch, _) = open("windows", &[]).await;
    let launch = launch.unwrap();
    assert_eq!(launch.args, ["/K"]);
    assert!(launch.console);
    assert_eq!(launch.directory.as_deref(), Some(src.as_path()));

    // The folder is never on Windows Terminal's command line.
    let (_, launch, status) = open("windows", &["wt"]).await;
    let launch = launch.unwrap();
    assert_eq!(launch.args, ["-d", "."]);
    assert!(!launch.console);
    assert_eq!(launch.directory.as_deref(), Some(src.as_path()));
    assert_eq!(status["source"], "path");

    let (opened, launch, status) = open("linux", &[]).await;
    assert_eq!(opened.unwrap_err().code, "TERMINAL_NOT_AVAILABLE");
    assert!(launch.is_none());
    assert_eq!(status["error"], "Supported terminal launcher not found.");
}

#[tokio::test]
async fn terminals_open_folders_only() {
    let (_temp, root) = workspace();
    let (system, launches) = system("linux", &["xterm"], false);
    let terminals = ProjectTerminals::on(FakeProjects::new(&[("p", &root)]), system);
    let error = terminals
        .open_project("p", terminal(Some("src/main file.ts")))
        .await;
    assert_eq!(error.unwrap_err().code, "PROJECT_PATH_NOT_DIRECTORY");
    assert!(launches.lock().unwrap().is_empty());
}
