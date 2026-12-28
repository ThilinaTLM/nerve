//! What a launch row shows and the context menus offer: a port of the web's
//! `launch-menu.ts` and the menu of `LaunchRunRow.svelte`. Pure: the menus
//! are lists of [`Item`]s naming an [`Action`]; the panel runs the actions.

use nerve_ui::IconName;
use nerve_ui::platform::Platform;

use super::projection::{DefinitionEntry, Label, RunEntry, definition_label};
use super::tree::FolderOption;
use super::types::{EntryRef, LaunchRecord, LaunchStatus, RunPolicy};

/// What the user may do right now, from the model's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub start: bool,
    pub cancel: bool,
    pub restart: bool,
    pub remove: bool,
    pub logs: bool,
    pub copy: bool,
    /// Edit definitions and folders: needs a valid catalog snapshot.
    pub manage: bool,
}

impl Capabilities {
    #[cfg(test)]
    pub const ALL: Self = Self {
        start: true,
        cancel: true,
        restart: true,
        remove: true,
        logs: true,
        copy: true,
        manage: true,
    };
}

/// What choosing a menu item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    OpenLogs(String),
    CleanUpRuns(Vec<String>),
    /// Start saved launches, by definition id.
    Run(Vec<String>),
    Restart(Vec<String>),
    Stop(Vec<String>),
    ForceKill(String),
    Edit(String),
    Duplicate(String),
    Delete(Vec<String>),
    Copy(String),
    MoveTo(Vec<EntryRef>, Option<String>),
    Step(EntryRef, Step),
    NewLaunch(Option<String>),
    NewFolder(Option<String>),
    RenameFolder(String),
    DeleteFolder(String),
    RemoveRun(String),
    SaveRunAsLaunch(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Action {
        label: String,
        icon: Option<IconName>,
        disabled: bool,
        destructive: bool,
        shortcut: Option<&'static str>,
        action: Action,
    },
    Header(String),
    Separator,
}

impl Item {
    fn new(label: impl Into<String>, icon: IconName, disabled: bool, action: Action) -> Self {
        Self::Action {
            label: label.into(),
            icon: Some(icon),
            disabled,
            destructive: false,
            shortcut: None,
            action,
        }
    }

    fn destructive(mut self) -> Self {
        if let Self::Action { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }

    fn shortcut(mut self, hint: &'static str) -> Self {
        if let Self::Action { shortcut, .. } = &mut self {
            *shortcut = Some(hint);
        }
        self
    }
}

/// What a launch row shows and offers, derived from its entry.
pub struct EntryView {
    pub latest: Option<LaunchRecord>,
    /// `None`: never run (the "saved" state).
    pub status: Option<LaunchStatus>,
    pub label: Label,
    pub command: String,
    pub cwd: Option<String>,
    pub active_run: Option<LaunchRecord>,
    pub can_start: bool,
    pub run_label: &'static str,
    /// Finished runs other than the latest, which cleaning up removes.
    pub cleanable_runs: Vec<String>,
    pub tooltip: String,
}

pub fn entry_view(entry: &DefinitionEntry) -> EntryView {
    let latest = entry.latest_run.clone();
    let definition = &entry.definition;
    let concurrent = definition.run_policy == RunPolicy::Concurrent;
    let active_run = entry.active_runs.first().cloned();
    let tooltip = [
        Some(definition.command.clone()),
        definition.cwd.clone(),
        definition.port.map(|port| format!("TCP port {port}")),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    EntryView {
        status: latest.as_ref().map(|run| run.status),
        label: definition_label(definition),
        command: definition.command.clone(),
        cwd: definition.cwd.clone().filter(|cwd| !cwd.is_empty()),
        can_start: concurrent || entry.active_runs.is_empty(),
        run_label: if concurrent && active_run.is_some() {
            "Start another run"
        } else {
            "Run launch"
        },
        cleanable_runs: entry
            .runs
            .iter()
            .filter(|run| run.is_removable && Some(&run.run.id) != latest.as_ref().map(|l| &l.id))
            .map(|run| run.run.id.clone())
            .collect(),
        tooltip,
        active_run,
        latest,
    }
}

/// The context menu of one launch, without the move items.
pub fn definition_menu(entry: &DefinitionEntry, caps: &Capabilities) -> Vec<Item> {
    let view = entry_view(entry);
    let id = entry.definition.id.clone();
    let mut items = Vec::new();
    if let Some(latest) = &view.latest {
        items.push(Item::new(
            "Open logs",
            IconName::Terminal,
            !caps.logs,
            Action::OpenLogs(latest.id.clone()),
        ));
    }
    if !view.cleanable_runs.is_empty() {
        items.push(
            Item::new(
                "Clean up runs",
                IconName::Trash2,
                !caps.remove,
                Action::CleanUpRuns(view.cleanable_runs.clone()),
            )
            .destructive(),
        );
    }
    if view.can_start {
        items.push(Item::new(
            view.run_label,
            IconName::Play,
            !caps.start,
            Action::Run(vec![id.clone()]),
        ));
    }
    if let Some(active) = &view.active_run {
        items.push(Item::new(
            "Restart",
            IconName::RotateCw,
            !caps.restart,
            Action::Restart(vec![active.id.clone()]),
        ));
        if active.status != LaunchStatus::Stopping {
            items.push(Item::new(
                "Stop",
                IconName::Square,
                !caps.cancel,
                Action::Stop(vec![active.id.clone()]),
            ));
        } else {
            items.push(
                Item::new(
                    "Force kill",
                    IconName::Skull,
                    !caps.cancel,
                    Action::ForceKill(active.id.clone()),
                )
                .destructive(),
            );
        }
    }
    if !items.is_empty() {
        items.push(Item::Separator);
    }
    items.push(Item::new(
        "Edit launch",
        IconName::Pencil,
        !caps.manage,
        Action::Edit(id.clone()),
    ));
    items.push(Item::new(
        "Duplicate launch",
        IconName::Copy,
        !caps.manage,
        Action::Duplicate(id.clone()),
    ));
    items.push(
        Item::new(
            "Delete launch",
            IconName::Trash2,
            !caps.manage,
            Action::Delete(vec![id]),
        )
        .destructive(),
    );
    let mut trailing = Vec::new();
    if !view.command.is_empty() {
        trailing.push(Item::new(
            "Copy command",
            IconName::Copy,
            !caps.copy,
            Action::Copy(view.command.clone()),
        ));
    }
    if let Some(cwd) = &view.cwd {
        trailing.push(Item::new(
            "Copy working directory",
            IconName::Folder,
            !caps.copy,
            Action::Copy(cwd.clone()),
        ));
    }
    if !trailing.is_empty() {
        items.push(Item::Separator);
        items.extend(trailing);
    }
    items
}

fn noun(count: usize) -> String {
    format!("{count} launch{}", if count == 1 { "" } else { "es" })
}

/// The menu for several selected launches; folders in the selection only move.
pub fn bulk_menu(entries: &[&DefinitionEntry], caps: &Capabilities) -> Vec<Item> {
    let views: Vec<(&DefinitionEntry, EntryView)> =
        entries.iter().map(|e| (*e, entry_view(e))).collect();
    let startable: Vec<String> = views
        .iter()
        .filter(|(_, v)| v.can_start)
        .map(|(e, _)| e.definition.id.clone())
        .collect();
    let running: Vec<String> = views
        .iter()
        .filter_map(|(_, v)| v.active_run.as_ref())
        .filter(|run| run.status != LaunchStatus::Stopping)
        .map(|run| run.id.clone())
        .collect();
    let mut items = Vec::new();
    if !startable.is_empty() {
        items.push(Item::new(
            format!("Run {}", noun(startable.len())),
            IconName::Play,
            !caps.start,
            Action::Run(startable),
        ));
    }
    if !running.is_empty() {
        items.push(Item::new(
            format!("Restart {}", noun(running.len())),
            IconName::RotateCw,
            !caps.restart,
            Action::Restart(running.clone()),
        ));
        items.push(Item::new(
            format!("Stop {}", noun(running.len())),
            IconName::Square,
            !caps.cancel,
            Action::Stop(running),
        ));
    }
    if !entries.is_empty() {
        if !items.is_empty() {
            items.push(Item::Separator);
        }
        items.push(
            Item::new(
                format!("Delete {}", noun(entries.len())),
                IconName::Trash2,
                !caps.manage,
                Action::Delete(entries.iter().map(|e| e.definition.id.clone()).collect()),
            )
            .destructive(),
        );
    }
    items
}

/// What the "Move to" items need to know about the rows they move.
pub struct MoveMenu<'a> {
    pub disabled: bool,
    pub entries: Vec<EntryRef>,
    pub folders: &'a [FolderOption],
    /// The folder every entry already sits in, when they share one
    /// (`Some(None)`: the top level).
    pub current_folder: Option<Option<String>>,
    /// One-slot moves for a single row: the row, and whether each direction
    /// has a neighbour.
    pub step: Option<StepMenu>,
}

pub struct StepMenu {
    pub entry: EntryRef,
    pub up: bool,
    pub down: bool,
}

/// "Move to" (a header and a destination per folder; the menu has no
/// submenus), and the one-slot moves.
pub fn move_menu(menu: &MoveMenu) -> Vec<Item> {
    let mut items = vec![Item::Header("Move to".into())];
    let at = |folder: Option<&str>| {
        menu.current_folder
            .as_ref()
            .is_some_and(|current| current.as_deref() == folder)
    };
    items.push(Item::new(
        "Top level",
        IconName::FolderInput,
        menu.disabled || at(None),
        Action::MoveTo(menu.entries.clone(), None),
    ));
    for folder in menu.folders {
        items.push(Item::new(
            folder.label.clone(),
            IconName::Folder,
            menu.disabled || at(Some(&folder.id)),
            Action::MoveTo(menu.entries.clone(), Some(folder.id.clone())),
        ));
    }
    if let Some(step) = &menu.step {
        let mac = Platform::current().is_mac();
        items.push(Item::Separator);
        items.push(
            Item::new(
                "Move up",
                IconName::ArrowUp,
                menu.disabled || !step.up,
                Action::Step(step.entry.clone(), Step::Up),
            )
            .shortcut(if mac { "⌥↑" } else { "Alt+↑" }),
        );
        items.push(
            Item::new(
                "Move down",
                IconName::ArrowDown,
                menu.disabled || !step.down,
                Action::Step(step.entry.clone(), Step::Down),
            )
            .shortcut(if mac { "⌥↓" } else { "Alt+↓" }),
        );
    }
    items
}

/// The menu of a folder row; `empty` says it has no children.
pub fn folder_menu(
    folder_id: &str,
    empty: bool,
    caps: &Capabilities,
    moves: &MoveMenu,
) -> Vec<Item> {
    let mut items = vec![
        Item::new(
            "New launch inside",
            IconName::Plus,
            !caps.manage,
            Action::NewLaunch(Some(folder_id.into())),
        ),
        Item::new(
            "New folder inside",
            IconName::FolderPlus,
            !caps.manage,
            Action::NewFolder(Some(folder_id.into())),
        ),
        Item::Separator,
        Item::new(
            "Rename folder",
            IconName::NotebookPen,
            !caps.manage,
            Action::RenameFolder(folder_id.into()),
        )
        .shortcut("F2"),
        Item::Separator,
    ];
    items.extend(move_menu(moves));
    items.push(Item::Separator);
    items.push(
        Item::new(
            "Delete empty folder",
            IconName::Trash2,
            !caps.manage || !empty,
            Action::DeleteFolder(folder_id.into()),
        )
        .destructive(),
    );
    items
}

/// The menu of a run row.
pub fn run_menu(entry: &RunEntry, caps: &Capabilities) -> Vec<Item> {
    let run = &entry.run;
    let mut items = vec![
        Item::new(
            "Open logs",
            IconName::Terminal,
            !caps.logs,
            Action::OpenLogs(run.id.clone()),
        ),
        Item::new(
            "Restart",
            IconName::RotateCw,
            !caps.restart,
            Action::Restart(vec![run.id.clone()]),
        ),
    ];
    if let (Some(definition), true) = (&entry.definition, entry.is_removable) {
        items.push(Item::new(
            "Run again",
            IconName::Play,
            !caps.start,
            Action::Run(vec![definition.id.clone()]),
        ));
    }
    if entry.is_active && run.status != LaunchStatus::Stopping {
        items.push(Item::new(
            "Stop",
            IconName::Square,
            !caps.cancel,
            Action::Stop(vec![run.id.clone()]),
        ));
    }
    if entry.can_force_kill {
        items.push(
            Item::new(
                "Force kill",
                IconName::Skull,
                !caps.cancel,
                Action::ForceKill(run.id.clone()),
            )
            .destructive(),
        );
    }
    if entry.definition.is_none() {
        items.push(Item::Separator);
        items.push(Item::new(
            "Save as launch",
            IconName::Save,
            !caps.manage,
            Action::SaveRunAsLaunch(run.id.clone()),
        ));
    }
    items.push(Item::Separator);
    items.push(Item::new(
        "Copy command",
        IconName::Copy,
        !caps.copy,
        Action::Copy(run.command.clone()),
    ));
    items.push(Item::new(
        "Copy working directory",
        IconName::Folder,
        !caps.copy,
        Action::Copy(run.cwd.clone()),
    ));
    if entry.is_removable {
        items.push(
            Item::new(
                "Remove run",
                IconName::Trash2,
                !caps.remove,
                Action::RemoveRun(run.id.clone()),
            )
            .destructive(),
        );
    }
    items
}

/// The menu of empty space in the tree.
pub fn empty_area_menu(caps: &Capabilities) -> Vec<Item> {
    vec![
        Item::new(
            "New launch here",
            IconName::Plus,
            !caps.manage,
            Action::NewLaunch(None),
        ),
        Item::new(
            "New folder here",
            IconName::FolderPlus,
            !caps.manage,
            Action::NewFolder(None),
        ),
    ]
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
