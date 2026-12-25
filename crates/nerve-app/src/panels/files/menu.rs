//! The context menus as data: which items a file, a folder, the project root
//! and a multi-selection offer, in the web's order (`file-explorer-menu.ts`).
//! The panel turns the items into `MenuEntry`s and runs the actions.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Open,
    NewFile,
    NewFolder,
    Rename,
    Duplicate,
    Cut,
    Copy,
    Paste,
    Undo,
    Mention,
    OpenDefault,
    Reveal,
    OpenVsCode,
    OpenZed,
    OpenTerminal,
    CopyPath,
    CopyRelativePath,
    Trash,
}

/// What the menu is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTarget {
    /// The project root (the empty space under the rows).
    Root,
    Entry {
        is_dir: bool,
        symlink: bool,
    },
    /// Several rows; the menu acts on all of them.
    Selection {
        count: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Action {
        action: MenuAction,
        label: String,
        shortcut: Option<&'static str>,
        destructive: bool,
        disabled: bool,
    },
    Header(String),
    Separator,
}

/// Key hints in the platform's words.
#[derive(Clone, Copy)]
pub struct Shortcuts {
    pub rename: &'static str,
    pub duplicate: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub undo: &'static str,
    pub delete: &'static str,
}

impl Shortcuts {
    pub fn for_platform(mac: bool) -> Self {
        if mac {
            Self {
                rename: "F2",
                duplicate: "⌘D",
                cut: "⌘X",
                copy: "⌘C",
                paste: "⌘V",
                undo: "⌘Z",
                delete: "⌘⌫",
            }
        } else {
            Self {
                rename: "F2",
                duplicate: "Ctrl+D",
                cut: "Ctrl+X",
                copy: "Ctrl+C",
                paste: "Ctrl+V",
                undo: "Ctrl+Z",
                delete: "Del",
            }
        }
    }
}

fn item(action: MenuAction, label: &str, shortcut: Option<&'static str>) -> MenuItem {
    MenuItem::Action {
        action,
        label: label.to_string(),
        shortcut,
        destructive: false,
        disabled: false,
    }
}

fn trash(shortcut: &'static str) -> MenuItem {
    MenuItem::Action {
        action: MenuAction::Trash,
        label: "Move to trash".into(),
        shortcut: Some(shortcut),
        destructive: true,
        disabled: false,
    }
}

/// What the daemon's machine can open a path in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Launchers {
    pub vscode: bool,
    pub zed: bool,
    pub terminal: bool,
}

/// The editors, and for a directory the terminal (they run where the daemon
/// does).
fn launch_items(directory: bool, launchers: Launchers) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if launchers.vscode {
        items.push(item(MenuAction::OpenVsCode, "Open in VS Code", None));
    }
    if launchers.zed {
        items.push(item(MenuAction::OpenZed, "Open in Zed", None));
    }
    if directory && launchers.terminal {
        items.push(item(MenuAction::OpenTerminal, "Open in Terminal", None));
    }
    if !items.is_empty() {
        items.insert(0, MenuItem::Separator);
    }
    items
}

/// Opening in the system's default app and showing in the file manager need
/// the project on this machine. With a remote daemon a file can only be
/// opened as a downloaded copy, and a folder not at all.
fn native_items(file: bool) -> Vec<MenuItem> {
    if crate::files::local::daemon_is_local() {
        vec![
            MenuItem::Separator,
            item(MenuAction::OpenDefault, "Open in default app", None),
            item(MenuAction::Reveal, "Show in file manager", None),
        ]
    } else if file {
        vec![
            MenuItem::Separator,
            item(MenuAction::OpenDefault, "Open a copy", None),
        ]
    } else {
        Vec::new()
    }
}

/// `undo` names what Undo would reverse ("Undo move"), if anything.
pub fn build_menu(
    target: MenuTarget,
    can_paste: bool,
    undo: Option<&str>,
    shortcuts: &Shortcuts,
    launchers: Launchers,
) -> Vec<MenuItem> {
    use MenuAction::*;
    let s = shortcuts;
    let undo = undo.map(|label| item(Undo, label, Some(s.undo)));
    let mut items = Vec::new();
    match target {
        MenuTarget::Root => {
            items.push(item(NewFile, "New file", None));
            items.push(item(NewFolder, "New folder", None));
            if can_paste {
                items.push(item(Paste, "Paste", Some(s.paste)));
            }
            items.extend(undo);
            items.extend(launch_items(true, launchers));
            items.extend(native_items(false));
            items.push(MenuItem::Separator);
            items.push(item(CopyPath, "Copy path", None));
        }
        MenuTarget::Entry { is_dir, symlink } => {
            let directory = is_dir && !symlink;
            items.push(MenuItem::Action {
                action: Open,
                label: "Open".into(),
                shortcut: None,
                destructive: false,
                disabled: is_dir && symlink,
            });
            if directory {
                items.push(MenuItem::Separator);
                items.push(item(NewFile, "New file", None));
                items.push(item(NewFolder, "New folder", None));
            }
            items.push(MenuItem::Separator);
            items.push(item(Rename, "Rename", Some(s.rename)));
            items.push(item(Duplicate, "Duplicate", Some(s.duplicate)));
            items.push(item(Cut, "Cut", Some(s.cut)));
            items.push(item(Copy, "Copy", Some(s.copy)));
            if directory && can_paste {
                items.push(item(Paste, "Paste", Some(s.paste)));
            }
            items.extend(undo);
            items.push(MenuItem::Separator);
            items.push(item(Mention, "Mention in conversation", None));
            items.extend(launch_items(is_dir, launchers));
            items.extend(native_items(!directory));
            items.push(MenuItem::Separator);
            items.push(item(CopyPath, "Copy path", None));
            items.push(item(CopyRelativePath, "Copy relative path", None));
            items.push(MenuItem::Separator);
            items.push(trash(s.delete));
        }
        MenuTarget::Selection { count } => {
            items.push(MenuItem::Header(format!("{count} items selected")));
            items.push(item(Cut, "Cut", Some(s.cut)));
            items.push(item(Copy, "Copy", Some(s.copy)));
            items.extend(undo);
            items.push(MenuItem::Separator);
            items.push(item(Mention, "Mention in conversation", None));
            items.push(item(CopyRelativePath, "Copy paths", None));
            items.push(MenuItem::Separator);
            items.push(trash(s.delete));
        }
    }
    items
}

#[cfg(test)]
#[path = "tests/menu.rs"]
mod tests;
