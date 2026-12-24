//! The Launches panel's forms: creating and editing a saved launch, and
//! creating and renaming a folder (the web's `LaunchDefinitionDialog` and
//! `LaunchFolderDialog`).

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{TextArea, TextAreaEvent};

use crate::launches::projection::{DefinitionRequest, definition_request, parse_port};
use crate::launches::tree::FolderOption;
use crate::launches::types::{LaunchDefinition, LaunchRecord, RunPolicy};
use crate::launches::{LaunchModel, Outcome};

/// The destination value of "Top level" in the folder pickers.
const ROOT: &str = "__root__";

/// A single-line (or multi-line) field that re-renders its form as it changes.
fn field<T: 'static>(
    placeholder: &str,
    initial: &str,
    single_line: bool,
    submit: fn(&mut T, &mut Window, &mut Context<T>),
    window: &mut Window,
    cx: &mut Context<T>,
) -> (Entity<TextArea>, Subscription) {
    let input = cx.new(|cx| {
        let mut area = TextArea::new(cx)
            .placeholder(placeholder.to_string())
            .single_line(single_line);
        area.load_document(initial.to_string(), cx);
        area
    });
    let subscription = cx.subscribe_in(
        &input,
        window,
        move |this, _, event: &TextAreaEvent, window, cx| match event {
            TextAreaEvent::Changed => cx.notify(),
            TextAreaEvent::Submit => submit(this, window, cx),
            _ => {}
        },
    );
    (input, subscription)
}

/// Why saving failed, under the fields.
fn failure(error: SharedString, cx: &App) -> impl IntoElement + use<> {
    div()
        .text_role(TextRole::Caption)
        .text_color(cx.theme().colors.destructive.fg)
        .child(error)
}

fn folder_options(folders: &[FolderOption]) -> Vec<(SharedString, SharedString)> {
    std::iter::once((ROOT.into(), "Top level".into()))
        .chain(
            folders
                .iter()
                .map(|f| (f.id.clone().into(), f.label.clone().into())),
        )
        .collect()
}

fn destination(value: &SharedString) -> Option<String> {
    (value.as_ref() != ROOT).then(|| value.to_string())
}

/// Waits for the model's answer, then closes the dialog or shows the failure.
fn finish<T: 'static>(
    outcome: Outcome,
    window: &mut Window,
    cx: &mut Context<T>,
    done: fn(&mut T, Result<(), String>, &mut Window, &mut Context<T>),
) {
    cx.spawn_in(window, async move |this, cx| {
        let result = outcome.await;
        let _ = this.update_in(cx, |this, window, cx| done(this, result, window, cx));
    })
    .detach();
}

// ---------- the launch form ----------

/// What the launch form is for.
pub enum DefinitionMode {
    Create {
        parent_folder_id: Option<String>,
    },
    Edit(LaunchDefinition),
    Duplicate(LaunchDefinition),
    /// A run saved as a launch; the run stays linked to it.
    SaveRun {
        run: LaunchRecord,
        project_cwd: String,
    },
}

pub struct DefinitionDialog {
    focus: FocusHandle,
    model: Entity<LaunchModel>,
    mode: DefinitionMode,
    name: Entity<TextArea>,
    command: Entity<TextArea>,
    port: Entity<TextArea>,
    cwd: Entity<TextArea>,
    policy: SharedString,
    folder: SharedString,
    folders: Vec<FolderOption>,
    saving: bool,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl DefinitionDialog {
    pub fn open(
        model: Entity<LaunchModel>,
        mode: DefinitionMode,
        folders: Vec<FolderOption>,
        project_cwd: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(model, mode, folders, project_cwd, window, cx));
        let name = view.read(cx).name.focus_handle(cx);
        ModalLayer::open(
            view,
            ModalOptions {
                keep_on_outside_click: true,
                ..Default::default()
            },
            window,
            cx,
        );
        window.focus(&name, cx);
    }

    fn new(
        model: Entity<LaunchModel>,
        mode: DefinitionMode,
        folders: Vec<FolderOption>,
        project_cwd: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The fields the form starts with.
        let (label, command, cwd, port, policy, parent) = match &mode {
            DefinitionMode::Create { parent_folder_id } => (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                RunPolicy::Single,
                parent_folder_id.clone(),
            ),
            DefinitionMode::Edit(d) => (
                d.label.clone().unwrap_or_default(),
                d.command.clone(),
                d.cwd.clone().unwrap_or_default(),
                d.port.map(|p| p.to_string()).unwrap_or_default(),
                d.run_policy,
                d.parent_folder_id.clone(),
            ),
            DefinitionMode::Duplicate(d) => (
                d.label.clone().unwrap_or_default(),
                d.command.clone(),
                d.cwd.clone().unwrap_or_default(),
                d.port.map(|p| p.to_string()).unwrap_or_default(),
                d.run_policy,
                d.parent_folder_id.clone(),
            ),
            DefinitionMode::SaveRun { run, project_cwd } => (
                run.display_name
                    .clone()
                    .or_else(|| run.name.clone())
                    .unwrap_or_default(),
                run.command.clone(),
                if &run.cwd == project_cwd {
                    String::new()
                } else {
                    run.cwd.clone()
                },
                String::new(),
                RunPolicy::Single,
                None,
            ),
        };
        let (name, s1) = field("web-dev", &label, true, Self::save, window, cx);
        let (command, s2) = field("pnpm dev", &command, false, Self::save, window, cx);
        let (port, s3) = field("3000", &port, true, Self::save, window, cx);
        let placeholder = if project_cwd.is_empty() {
            "Default working directory".to_string()
        } else {
            format!("Default: {project_cwd}")
        };
        let (cwd, s4) = field(&placeholder, &cwd, true, Self::save, window, cx);
        cwd.update(cx, |input, cx| {
            input.set_accessible_name("Working directory", cx)
        });
        Self {
            focus: cx.focus_handle(),
            model,
            mode,
            name,
            command,
            port,
            cwd,
            policy: policy.as_str().into(),
            folder: parent.unwrap_or_else(|| ROOT.to_string()).into(),
            folders,
            saving: false,
            error: None,
            _subscriptions: vec![s1, s2, s3, s4],
        }
    }

    fn request(&self, cx: &App) -> Option<DefinitionRequest> {
        let text = |input: &Entity<TextArea>| input.read(cx).text().to_string();
        definition_request(
            &text(&self.name),
            &text(&self.command),
            &text(&self.cwd),
            &text(&self.port),
            if self.policy.as_ref() == "concurrent" {
                RunPolicy::Concurrent
            } else {
                RunPolicy::Single
            },
        )
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(request) = self.request(cx) else {
            return;
        };
        let destination = destination(&self.folder);
        let outcome = self.model.update(cx, |model, cx| match &self.mode {
            DefinitionMode::Edit(definition) => {
                model.update_definition(definition.id.clone(), request, cx)
            }
            DefinitionMode::SaveRun { run, .. } => {
                model.create_definition(request, destination, Some(run.id.clone()), cx)
            }
            _ => model.create_definition(request, destination, None, cx),
        });
        self.saving = true;
        self.error = None;
        cx.notify();
        finish(
            outcome,
            window,
            cx,
            |this, result, window, cx| match result {
                Ok(()) => ModalLayer::close(window, cx),
                // The model told the panel too; the form stays open to retry.
                Err(e) => {
                    this.saving = false;
                    this.error = Some(e.into());
                    cx.notify();
                }
            },
        );
    }

    /// The title, what is worth knowing beyond it, and the main button.
    fn texts(&self) -> (&'static str, Option<&'static str>, &'static str) {
        match &self.mode {
            DefinitionMode::Create { .. } => ("Create launch", None, "Create launch"),
            DefinitionMode::Edit(_) => (
                "Edit launch",
                Some("Existing runs keep their original command."),
                "Save launch",
            ),
            DefinitionMode::Duplicate(_) => ("Duplicate launch", None, "Create duplicate"),
            DefinitionMode::SaveRun { .. } => (
                "Save as launch configuration",
                Some("The run stays linked to the new launch."),
                "Save launch",
            ),
        }
    }
}

impl Focusable for DefinitionDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for DefinitionDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let (title, description, submit) = self.texts();
        let port_error = parse_port(self.port.read(cx).text())
            .is_err()
            .then_some("Enter a TCP port between 1 and 65535.");
        let can_save = !self.saving && self.request(cx).is_some();
        let editing = matches!(self.mode, DefinitionMode::Edit(_));
        let this = cx.entity().downgrade();
        let set_policy = {
            let this = this.clone();
            move |value: &SharedString, _: &mut Window, cx: &mut App| {
                let value = value.clone();
                let _ = this.update(cx, |this, cx| {
                    this.policy = value;
                    cx.notify();
                });
            }
        };
        let set_folder = move |value: &SharedString, _: &mut Window, cx: &mut App| {
            let value = value.clone();
            let _ = this.update(cx, |this, cx| {
                this.folder = value;
                cx.notify();
            });
        };
        DialogShell::new("launch-definition-dialog", &self.focus, title)
            .size(DialogSize::Small)
            .when_some(description, |d, text| d.description(text))
            .child(TextInput::new(&self.name).label("Name"))
            .when(!editing, |d| {
                d.child(
                    FormField::new("Folder").control(
                        Select::new(
                            "launch-folder",
                            "Launch folder",
                            folder_options(&self.folders),
                            self.folder.clone(),
                        )
                        .full_width()
                        .on_change(set_folder),
                    ),
                )
            })
            .child(
                FormField::new("Command")
                    .control(
                        TextInput::new(&self.command)
                            .min_lines(3.)
                            .max_lines(6.),
                    )
                    .hint("This is the shell command run by the play button.")
                    .stacked(),
            )
            .child(
                TextInput::new(&self.port)
                    .label("Port")
                    .hint("Optional TCP port to check before this launch starts.")
                    .error(port_error),
            )
            .child(
                FormField::new("Run policy")
                    .control(
                        Select::new(
                            "launch-run-policy",
                            "Launch run policy",
                            vec![
                                ("single".into(), "Single run".into()),
                                ("concurrent".into(), "Concurrent runs".into()),
                            ],
                            self.policy.clone(),
                        )
                        .full_width()
                        .on_change(set_policy),
                    )
                    .hint("Single run focuses an existing process. Concurrent runs may start another process."),
            )
            .child(
                TextInput::new(&self.cwd)
                    .label("Directory")
                    .hint("Where the command runs. Leave blank to use the project directory. Relative paths resolve from it."),
            )
            .children(self.error.clone().map(|error| failure(error, cx)))
            .footer(
                Button::new("launch-definition-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("launch-definition-save", submit)
                    .style(ButtonStyle::Solid)
                    .disabled(!can_save)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}

// ---------- the folder form ----------

pub enum FolderMode {
    Create {
        parent_folder_id: Option<String>,
    },
    /// `siblings` are the other folders' names in the same parent.
    Rename {
        folder_id: String,
        label: String,
        siblings: Vec<String>,
    },
}

pub struct FolderDialog {
    focus: FocusHandle,
    model: Entity<LaunchModel>,
    mode: FolderMode,
    name: Entity<TextArea>,
    parent: SharedString,
    folders: Vec<FolderOption>,
    saving: bool,
    error: Option<SharedString>,
    _subscription: Subscription,
}

impl FolderDialog {
    pub fn open(
        model: Entity<LaunchModel>,
        mode: FolderMode,
        folders: Vec<FolderOption>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let (initial, parent) = match &mode {
                FolderMode::Create { parent_folder_id } => {
                    (String::new(), parent_folder_id.clone())
                }
                FolderMode::Rename { label, .. } => (label.clone(), None),
            };
            let (name, subscription) = field("Services", &initial, true, Self::save, window, cx);
            Self {
                focus: cx.focus_handle(),
                model,
                mode,
                name,
                parent: parent.unwrap_or_else(|| ROOT.to_string()).into(),
                folders,
                saving: false,
                error: None,
                _subscription: subscription,
            }
        });
        let name = view.read(cx).name.focus_handle(cx);
        ModalLayer::open(
            view,
            ModalOptions {
                keep_on_outside_click: true,
                ..Default::default()
            },
            window,
            cx,
        );
        window.focus(&name, cx);
    }

    fn label(&self, cx: &App) -> String {
        self.name.read(cx).text().trim().to_string()
    }

    /// Same key the daemon uses: trimmed, lower-cased.
    fn duplicate(&self, cx: &App) -> bool {
        match &self.mode {
            FolderMode::Rename { siblings, .. } => {
                let label = self.label(cx).to_lowercase();
                siblings.iter().any(|s| s.to_lowercase() == label)
            }
            FolderMode::Create { .. } => false,
        }
    }

    fn can_save(&self, cx: &App) -> bool {
        !self.saving && !self.label(cx).is_empty() && !self.duplicate(cx)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let label = self.label(cx);
        let parent = destination(&self.parent);
        let outcome = self.model.update(cx, |model, cx| match &self.mode {
            FolderMode::Create { .. } => model.create_folder(label, parent, cx),
            FolderMode::Rename { folder_id, .. } => {
                model.rename_folder(folder_id.clone(), label, cx)
            }
        });
        self.saving = true;
        self.error = None;
        cx.notify();
        finish(
            outcome,
            window,
            cx,
            |this, result, window, cx| match result {
                Ok(()) => ModalLayer::close(window, cx),
                Err(e) => {
                    this.saving = false;
                    this.error = Some(e.into());
                    cx.notify();
                }
            },
        );
    }
}

impl Focusable for FolderDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FolderDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let create = matches!(self.mode, FolderMode::Create { .. });
        let duplicate = self.duplicate(cx);
        let this = cx.entity().downgrade();
        let set_parent = move |value: &SharedString, _: &mut Window, cx: &mut App| {
            let value = value.clone();
            let _ = this.update(cx, |this, cx| {
                this.parent = value;
                cx.notify();
            });
        };
        DialogShell::new(
            "launch-folder-dialog",
            &self.focus,
            if create {
                "New folder"
            } else {
                "Rename folder"
            },
        )
        .size(DialogSize::Small)
        .description(if create {
            "Group launch configurations. Folders only organize; they never run."
        } else {
            "Folder names must be unique within their parent."
        })
        .child(
            TextInput::new(&self.name)
                .label("Name")
                .error(duplicate.then_some("A folder with this name already exists here.")),
        )
        .when(create, |d| {
            d.child(
                FormField::new("Location").control(
                    Select::new(
                        "launch-folder-parent",
                        "Folder location",
                        folder_options(&self.folders),
                        self.parent.clone(),
                    )
                    .full_width()
                    .on_change(set_parent),
                ),
            )
        })
        .children(self.error.clone().map(|error| failure(error, cx)))
        .footer(
            Button::new("launch-folder-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        )
        .footer(
            Button::new(
                "launch-folder-save",
                if create { "Create folder" } else { "Rename" },
            )
            .style(ButtonStyle::Solid)
            .disabled(!self.can_save(cx))
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
        )
    }
}
