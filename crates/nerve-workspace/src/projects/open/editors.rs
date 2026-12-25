//! VS Code and Zed: how to start them on this computer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nerve_contracts::{
    ExternalEditorStatus, ExternalEditorStatusSource as Source, ExternalEditorStatuses,
};
use nerve_contracts::{OpenProjectInEditorRequest, OpenProjectInEditorResponse, ProjectEditor};

use super::{Launch, System, launch_target, project};
use crate::ServiceError;
use crate::ports::Projects;

const EDITORS: [ProjectEditor; 2] = [ProjectEditor::Vscode, ProjectEditor::Zed];

struct Definition {
    name: &'static str,
    command: &'static str,
    mac_app: &'static str,
}

fn definition(editor: ProjectEditor) -> Definition {
    let (name, command, mac_app) = match editor {
        ProjectEditor::Vscode => ("VS Code", "code", "Visual Studio Code"),
        ProjectEditor::Zed => ("Zed", "zed", "Zed"),
    };
    Definition {
        name,
        command,
        mac_app,
    }
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// Where installers put the editor when it is not on `PATH`.
fn known_paths(editor: ProjectEditor) -> Vec<PathBuf> {
    let under =
        |name: &str, rest: &str| std::env::var_os(name).map(|base| PathBuf::from(base).join(rest));
    let local = home().join(".local").join("bin");
    let fixed = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
    if cfg!(windows) {
        let rest = match editor {
            ProjectEditor::Vscode => "Microsoft VS Code/Code.exe",
            ProjectEditor::Zed => "Zed/Zed.exe",
        };
        [
            under("LOCALAPPDATA", &format!("Programs/{rest}")),
            under("ProgramFiles", rest),
            under("ProgramFiles(x86)", rest),
        ]
        .into_iter()
        .flatten()
        .collect()
    } else if cfg!(target_os = "linux") {
        let mut paths = match editor {
            ProjectEditor::Vscode => fixed(&[
                "/usr/bin/code",
                "/usr/local/bin/code",
                "/snap/bin/code",
                "/usr/share/code/bin/code",
            ]),
            ProjectEditor::Zed => fixed(&[
                "/usr/bin/zed",
                "/usr/local/bin/zed",
                "/opt/zed/zed",
                "/snap/bin/zed",
            ]),
        };
        paths.push(local.join(definition(editor).command));
        paths
    } else {
        Vec::new()
    }
}

#[derive(Clone)]
struct Launcher {
    source: Source,
    executable: String,
    program: PathBuf,
    /// Before the directory.
    args: Vec<String>,
}

fn command_launcher(source: Source, path: PathBuf) -> Launcher {
    Launcher {
        source,
        executable: path.to_string_lossy().into_owned(),
        program: path,
        args: Vec::new(),
    }
}

async fn discover(system: &System, editor: ProjectEditor) -> Option<Launcher> {
    let definition = definition(editor.clone());
    if let Some(path) = system.find(definition.command.into()).await {
        return Some(command_launcher(Source::Path, path));
    }
    if system.os == "macos" {
        let bundle = format!("{}.app", definition.mac_app);
        for app in [
            PathBuf::from("/Applications").join(&bundle),
            home().join("Applications").join(&bundle),
        ] {
            if tokio::fs::try_exists(&app).await.unwrap_or(false) {
                return Some(Launcher {
                    source: Source::App,
                    executable: app.to_string_lossy().into_owned(),
                    program: "/usr/bin/open".into(),
                    args: vec!["-a".into(), definition.mac_app.into()],
                });
            }
        }
    }
    for known in known_paths(editor) {
        if let Some(path) = system.find(known.to_string_lossy().into_owned()).await {
            return Some(command_launcher(Source::KnownPath, path));
        }
    }
    None
}

fn unavailable(editor: ProjectEditor) -> ExternalEditorStatus {
    ExternalEditorStatus {
        available: false,
        source: None,
        executable: None,
        error: Some(format!("{} launcher not found.", definition(editor).name)),
    }
}

fn status(editor: ProjectEditor, launcher: Option<&Launcher>) -> ExternalEditorStatus {
    launcher.map_or_else(
        || unavailable(editor),
        |launcher| ExternalEditorStatus {
            available: true,
            source: Some(launcher.source.clone()),
            executable: Some(launcher.executable.clone()),
            error: None,
        },
    )
}

struct Known {
    launchers: [Option<Launcher>; 2],
    statuses: [ExternalEditorStatus; 2],
}

#[derive(Clone)]
pub struct ProjectEditors {
    projects: Arc<dyn Projects>,
    system: System,
    known: Arc<Mutex<Known>>,
}

impl ProjectEditors {
    pub fn new(projects: Arc<dyn Projects>) -> Self {
        Self::on(projects, System::real())
    }

    pub(super) fn on(projects: Arc<dyn Projects>, system: System) -> Self {
        Self {
            projects,
            system,
            known: Arc::new(Mutex::new(Known {
                launchers: [None, None],
                statuses: EDITORS.map(unavailable),
            })),
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn status_snapshot(&self) -> ExternalEditorStatuses {
        let [vscode, zed] = self.known().statuses.clone();
        ExternalEditorStatuses { vscode, zed }
    }

    pub async fn refresh(&self) -> ExternalEditorStatuses {
        for (index, editor) in EDITORS.into_iter().enumerate() {
            self.refresh_one(index, editor).await;
        }
        self.status_snapshot()
    }

    async fn refresh_one(&self, index: usize, editor: ProjectEditor) -> Option<Launcher> {
        let launcher = discover(&self.system, editor.clone()).await;
        let mut known = self.known();
        known.statuses[index] = status(editor, launcher.as_ref());
        known.launchers[index].clone_from(&launcher);
        launcher
    }

    pub async fn open_project(
        &self,
        project_id: &str,
        request: OpenProjectInEditorRequest,
    ) -> Result<OpenProjectInEditorResponse, ServiceError> {
        let (project_id, directory) = project(&self.projects, project_id)?;
        let editor = request.editor;
        let index = match editor {
            ProjectEditor::Vscode => 0,
            ProjectEditor::Zed => 1,
        };
        let held = self.known().launchers[index].clone();
        let launcher = match held {
            Some(launcher) => Some(launcher),
            None => self.refresh_one(index, editor.clone()).await,
        };
        let name = definition(editor.clone()).name;
        let Some(launcher) = launcher else {
            return Err(ServiceError::new(
                404,
                "EDITOR_NOT_AVAILABLE",
                format!("{name} is not available on this installation."),
            ));
        };
        let target = launch_target(directory, request.path.as_deref()).await?;
        let path = target.to_string_lossy().into_owned();
        let mut args = launcher.args;
        args.push(path.clone());
        let launch = Launch {
            program: launcher.program,
            args,
            directory: None,
            hidden: true,
        };
        (self.system.start)(launch)
            .map_err(|message| ServiceError::new(500, "EDITOR_OPEN_FAILED", message))?;
        Ok(OpenProjectInEditorResponse {
            project_id,
            editor,
            path,
        })
    }
}
