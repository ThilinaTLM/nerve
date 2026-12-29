//! The centre's open tabs: conversations and not-yet-sent drafts, kept in one
//! session per project (the web app's `workspace-tab-sessions.ts`): an
//! ordered list, the active tab and the most-recently-used order that picks
//! the tab to show when the active one closes. Switching project swaps the
//! session the accessors see. Pure data, so the rules are unit-tested.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::files::kind::DisplayMode;
use crate::git_diff::GitDiffTab;

/// A locally generated id of a draft; the daemon never sees it.
pub type DraftId = String;

/// A "New Conversation" tab. It creates nothing on the daemon until its
/// first message is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTab {
    pub id: DraftId,
    pub project_id: String,
    /// The profile it was started with (Forge, to repair a setting); `None` uses
    /// the project's default.
    pub profile: Option<String>,
    /// The composer holds unsent text for it.
    pub has_text: bool,
}

/// A Mermaid diagram opened from a message, shown on its own. It keeps
/// its source, so it outlives the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramTab {
    /// Derived from the source: the same diagram opens one tab.
    pub id: String,
    pub title: String,
    pub source: String,
}

impl DiagramTab {
    pub fn new(title: String, source: String) -> Self {
        Self {
            id: format!("diagram-{:016x}", fnv1a(&source)),
            title,
            source,
        }
    }
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A launch's output. One tab per launch entry (the web's `launchEntryId`:
/// a saved definition, a restart chain or a lone run), whichever of its runs
/// it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchOutputTab {
    /// The entry id, see `launch_output::entry_id`.
    pub id: String,
    /// The run shown; `None` follows the entry's newest run.
    pub run_id: Option<String>,
}

/// A background command's output (`async_bash`). One tab per command id, in
/// the project of the conversation that started it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandTab {
    /// The command id (`bash_…`).
    pub id: String,
    pub conversation_id: String,
    /// The command text, for the tab title until a log response carries the
    /// run's record (a restored tab).
    pub command: String,
}

/// A pull request's tab: its conversation, commits, checks and files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestTab {
    /// The repository's path in the project.
    pub repo: String,
    pub number: u64,
}

impl PullRequestTab {
    pub fn id(&self) -> String {
        format!("pr:{}:{}", self.repo, self.number)
    }
}

/// An issue's tab: its description and comments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueTab {
    /// The repository's path in the project.
    pub repo: String,
    pub number: u64,
}

impl IssueTab {
    pub fn id(&self) -> String {
        format!("issue:{}:{}", self.repo, self.number)
    }
}

/// A project file opened in a centre tab (`files::pane::FilePane`), one per
/// project and path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTab {
    pub project_id: String,
    /// As the daemon names it: project-relative, or absolute for a file
    /// outside the project.
    pub path: String,
    /// A line to show; not saved.
    pub line: Option<u32>,
    /// The view the user picked for the kinds with a rendered and a source
    /// view; `None` follows the kind's default.
    pub display: Option<DisplayMode>,
    /// Opened by a single click: the next preview replaces it, until the user
    /// keeps it. Not saved.
    pub preview: bool,
}

impl FileTab {
    pub fn new(project_id: impl Into<String>, path: impl Into<String>, line: Option<u32>) -> Self {
        Self {
            project_id: project_id.into(),
            path: path.into(),
            line,
            display: None,
            preview: false,
        }
    }

    pub fn previewing(mut self) -> Self {
        self.preview = true;
        self
    }

    /// The tab key's id.
    pub fn id(&self) -> String {
        format!("file:{}:{}", self.project_id, self.path)
    }

    pub fn file_name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path)
    }
}

/// The disk-against-draft comparison of a file tab, opened from its
/// changed-on-disk notice (`files::compare::ComparePane`). Not saved: it
/// needs the open file's unsaved text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareTab {
    pub project_id: String,
    /// The compared file, named as its [`FileTab`] names it.
    pub path: String,
}

impl CompareTab {
    pub fn new(file: &FileTab) -> Self {
        Self {
            project_id: file.project_id.clone(),
            path: file.path.clone(),
        }
    }

    /// The tab key's id.
    pub fn id(&self) -> String {
        format!("compare:{}:{}", self.project_id, self.path)
    }

    /// The id of the file tab it compares.
    pub fn file_id(&self) -> String {
        FileTab::new(self.project_id.clone(), self.path.clone(), None).id()
    }

    pub fn file_name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path)
    }
}

/// The Settings tab: at most one per project, bound to it for its whole
/// life. A window without a project has a User-only one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsTab {
    pub project_id: Option<String>,
    /// A page id of `settings::pages`.
    pub page: String,
    /// The open inner page's item.
    pub item: Option<String>,
    /// A linked section to scroll to; not saved.
    pub section: Option<String>,
    /// Counts the links that moved the tab, so its view follows each once.
    pub seq: u64,
}

impl SettingsTab {
    /// The tab key's id.
    pub fn id_for(project_id: Option<&str>) -> String {
        format!("settings:{}", project_id.unwrap_or_default())
    }

    pub fn id(&self) -> String {
        Self::id_for(self.project_id.as_deref())
    }
}

/// Which part of the next request a preview shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewSection {
    SystemPrompt,
    Tools,
}

/// A snapshot of the next request's system prompt and tool definitions, opened
/// from the composer context popover (the web's system-prompt pane). The
/// content is in memory only: the tab is not restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestPreviewTab {
    /// The conversation id or `pending:<draft id>` the snapshot was captured for.
    pub source_id: String,
    pub project_id: String,
    pub section: PreviewSection,
    pub system_prompt: String,
    /// The tool definitions rendered as Markdown; `None` when unavailable.
    pub tools_text: Option<String>,
    pub tool_count: Option<usize>,
}

impl RequestPreviewTab {
    /// The tab key's id.
    pub fn id(&self) -> String {
        format!("preview:{}", self.source_id)
    }

    /// The text for the section on screen; an unavailable preview explains
    /// itself in both sections.
    pub fn text(&self) -> &str {
        match self.section {
            PreviewSection::SystemPrompt => &self.system_prompt,
            PreviewSection::Tools => self.tools_text.as_deref().unwrap_or(&self.system_prompt),
        }
    }

    /// The Tools toggle's label, with the tool count when available.
    pub fn tools_label(&self) -> String {
        match self.tool_count {
            Some(count) => format!("Tools ({count})"),
            None => "Tools".to_string(),
        }
    }
}

/// One tool call's input and output. Not kept over a restart: the tab shows
/// what the transcript knows of the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCallTab {
    /// The daemon's tool call id.
    pub id: String,
    /// The tool's name.
    pub title: String,
    /// What it worked on, for the tooltip.
    pub detail: String,
    /// The next call opened takes this tab's place, see [`FileTab::preview`].
    pub preview: bool,
}

/// A centre tab. A kind of tab with its own output view (a background
/// command's) joins here as one more
/// variant, with its [`TabKey`] and [`SavedTab`] twins; the strip
/// (`shell/workspace.rs` `CentreTab`) only needs its icon, title, tooltip and
/// status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Conversation(String),
    Draft(DraftTab),
    Diagram(DiagramTab),
    LaunchOutput(LaunchOutputTab),
    Command(CommandTab),
    GitDiff(GitDiffTab),
    PullRequest(PullRequestTab),
    Issue(IssueTab),
    File(FileTab),
    Compare(CompareTab),
    RequestPreview(RequestPreviewTab),
    ToolCall(ToolCallTab),
    /// The graph of a conversation's branches, by conversation id. Not kept
    /// over a restart, and closed with its conversation.
    History(String),
    /// The application logs. Not kept over a restart.
    Logs,
    Settings(SettingsTab),
}

/// Identifies a tab.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TabKey {
    Conversation(String),
    Draft(DraftId),
    Diagram(String),
    /// A launch entry id.
    LaunchOutput(String),
    /// A background command id.
    Command(String),
    /// See [`GitDiffTab::id`].
    GitDiff(String),
    /// See [`PullRequestTab::id`].
    PullRequest(String),
    /// See [`IssueTab::id`].
    Issue(String),
    /// See [`FileTab::id`].
    File(String),
    /// See [`CompareTab::id`].
    Compare(String),
    /// See [`RequestPreviewTab::id`].
    RequestPreview(String),
    /// A tool call id.
    ToolCall(String),
    /// A conversation id.
    History(String),
    Logs,
    /// See [`SettingsTab::id`].
    Settings(String),
}

impl TabKey {
    /// The id inside the key, for element ids.
    pub fn id(&self) -> &str {
        match self {
            TabKey::Conversation(id)
            | TabKey::Draft(id)
            | TabKey::Diagram(id)
            | TabKey::LaunchOutput(id)
            | TabKey::Command(id)
            | TabKey::GitDiff(id)
            | TabKey::PullRequest(id)
            | TabKey::Issue(id)
            | TabKey::File(id)
            | TabKey::Compare(id)
            | TabKey::RequestPreview(id)
            | TabKey::ToolCall(id)
            | TabKey::History(id)
            | TabKey::Settings(id) => id,
            TabKey::Logs => "logs",
        }
    }
}

impl Tab {
    pub fn key(&self) -> TabKey {
        match self {
            Tab::Conversation(id) => TabKey::Conversation(id.clone()),
            Tab::Draft(draft) => TabKey::Draft(draft.id.clone()),
            Tab::Diagram(diagram) => TabKey::Diagram(diagram.id.clone()),
            Tab::LaunchOutput(launch) => TabKey::LaunchOutput(launch.id.clone()),
            Tab::Command(command) => TabKey::Command(command.id.clone()),
            Tab::GitDiff(diff) => TabKey::GitDiff(diff.id()),
            Tab::PullRequest(pr) => TabKey::PullRequest(pr.id()),
            Tab::Issue(issue) => TabKey::Issue(issue.id()),
            Tab::File(file) => TabKey::File(file.id()),
            Tab::Compare(compare) => TabKey::Compare(compare.id()),
            Tab::RequestPreview(preview) => TabKey::RequestPreview(preview.id()),
            Tab::ToolCall(call) => TabKey::ToolCall(call.id.clone()),
            Tab::History(id) => TabKey::History(id.clone()),
            Tab::Logs => TabKey::Logs,
            Tab::Settings(settings) => TabKey::Settings(settings.id()),
        }
    }
}

/// One project's tabs.
#[derive(Clone, Default)]
struct Session {
    items: Vec<Tab>,
    active: Option<TabKey>,
    /// Most recently used first; every open tab appears once.
    mru: Vec<TabKey>,
}

impl Session {
    fn position(&self, key: &TabKey) -> Option<usize> {
        self.items.iter().position(|t| &t.key() == key)
    }

    fn has_conversation(&self, id: &str) -> bool {
        self.position(&TabKey::Conversation(id.to_string()))
            .is_some()
    }

    fn draft(&self, id: &str) -> Option<&DraftTab> {
        self.items.iter().find_map(|t| match t {
            Tab::Draft(d) if d.id == id => Some(d),
            _ => None,
        })
    }

    fn touch(&mut self, key: TabKey) {
        self.mru.retain(|k| k != &key);
        self.mru.insert(0, key);
    }

    fn activate(&mut self, key: TabKey) {
        self.touch(key.clone());
        self.active = Some(key);
    }

    fn open_conversation(&mut self, id: &str) {
        if !self.has_conversation(id) {
            self.items.push(Tab::Conversation(id.to_string()));
        }
        self.activate(TabKey::Conversation(id.to_string()));
    }

    fn open_diagram(&mut self, diagram: DiagramTab) {
        let key = TabKey::Diagram(diagram.id.clone());
        if self.position(&key).is_none() {
            self.items.push(Tab::Diagram(diagram));
        }
        self.activate(key);
    }

    /// Opens (or finds) the entry's tab and activates it; `run_id` picks the
    /// run it shows.
    fn open_launch_output(&mut self, id: &str, run_id: Option<String>) {
        let key = TabKey::LaunchOutput(id.to_string());
        match self.items.iter_mut().find_map(|t| match t {
            Tab::LaunchOutput(l) if l.id == id => Some(l),
            _ => None,
        }) {
            Some(tab) => {
                if run_id.is_some() {
                    tab.run_id = run_id;
                }
            }
            None => self.items.push(Tab::LaunchOutput(LaunchOutputTab {
                id: id.to_string(),
                run_id,
            })),
        }
        self.activate(key);
    }

    /// Opens (or finds) the command's tab and activates it.
    fn open_command(&mut self, tab: CommandTab) {
        let key = TabKey::Command(tab.id.clone());
        match self.items.iter_mut().find_map(|t| match t {
            Tab::Command(c) if c.id == tab.id => Some(c),
            _ => None,
        }) {
            Some(open) => {
                open.conversation_id = tab.conversation_id;
                if !tab.command.is_empty() {
                    open.command = tab.command;
                }
            }
            None => self.items.push(Tab::Command(tab)),
        }
        self.activate(key);
    }

    fn open_pull_request(&mut self, pr: PullRequestTab) {
        let key = TabKey::PullRequest(pr.id());
        if self.position(&key).is_none() {
            self.items.push(Tab::PullRequest(pr));
        }
        self.activate(key);
    }

    fn open_issue(&mut self, issue: IssueTab) {
        let key = TabKey::Issue(issue.id());
        if self.position(&key).is_none() {
            self.items.push(Tab::Issue(issue));
        }
        self.activate(key);
    }

    fn open_git_diff(&mut self, diff: GitDiffTab) {
        let key = TabKey::GitDiff(diff.id());
        if self.position(&key).is_none() {
            self.items.push(Tab::GitDiff(diff));
        }
        self.activate(key);
    }

    fn open_compare(&mut self, compare: CompareTab) {
        let key = TabKey::Compare(compare.id());
        if self.position(&key).is_none() {
            self.items.push(Tab::Compare(compare));
        }
        self.activate(key);
    }

    /// Opens a request preview, replacing the snapshot of an open one for
    /// the same source, and activates it.
    fn open_request_preview(&mut self, tab: RequestPreviewTab) {
        let key = TabKey::RequestPreview(tab.id());
        match self.items.iter_mut().find_map(|t| match t {
            Tab::RequestPreview(existing) if existing.id() == tab.id() => Some(existing),
            _ => None,
        }) {
            Some(open) => *open = tab,
            None => self.items.push(Tab::RequestPreview(tab)),
        }
        self.activate(key);
    }

    /// Opens (or finds) the file's tab and activates it; `line` retargets an
    /// open tab.
    fn open_file(&mut self, file: FileTab) {
        let key = TabKey::File(file.id());
        match self.items.iter_mut().find_map(|t| match t {
            Tab::File(f) if f.id() == file.id() => Some(f),
            _ => None,
        }) {
            Some(open) => {
                if file.line.is_some() {
                    open.line = file.line;
                }
                // Opening for real keeps a preview; a preview click never
                // demotes a kept tab.
                if !file.preview {
                    open.preview = false;
                }
            }
            None => {
                let old = file.preview.then(|| {
                    (self.items.iter()).position(|t| matches!(t, Tab::File(f) if f.preview))
                });
                self.add_or_replace(Tab::File(file), old.flatten());
            }
        }
        self.activate(key);
    }

    /// Opens (or finds) the tool call's tab and activates it.
    fn open_history(&mut self, conversation_id: &str) {
        let key = TabKey::History(conversation_id.to_string());
        if self.position(&key).is_none() {
            let beside = self
                .position(&TabKey::Conversation(conversation_id.to_string()))
                .map_or(self.items.len(), |ix| ix + 1);
            self.items
                .insert(beside, Tab::History(conversation_id.to_string()));
        }
        self.activate(key);
    }

    fn open_logs(&mut self) {
        if self.position(&TabKey::Logs).is_none() {
            self.items.push(Tab::Logs);
        }
        self.activate(TabKey::Logs);
    }

    fn open_tool_call(&mut self, call: ToolCallTab) {
        let key = TabKey::ToolCall(call.id.clone());
        if self.position(&key).is_none() {
            let old = (self.items.iter()).position(|t| matches!(t, Tab::ToolCall(c) if c.preview));
            self.add_or_replace(Tab::ToolCall(call), old);
        }
        self.activate(key);
    }

    /// Adds a tab; a new preview takes the `old` one's place.
    fn add_or_replace(&mut self, tab: Tab, old: Option<usize>) {
        match old {
            Some(ix) => {
                let gone = self.items[ix].key();
                self.mru.retain(|k| k != &gone);
                self.items[ix] = tab;
            }
            None => self.items.push(tab),
        }
    }

    /// Turns a preview tab into a normal one; `false` when it is not one.
    fn keep(&mut self, key: &TabKey) -> bool {
        let Some(ix) = self.position(key) else {
            return false;
        };
        match &mut self.items[ix] {
            Tab::File(FileTab { preview, .. }) | Tab::ToolCall(ToolCallTab { preview, .. }) => {
                std::mem::take(preview)
            }
            _ => false,
        }
    }

    fn close(&mut self, key: &TabKey) -> Option<Tab> {
        let ix = self.position(key)?;
        let tab = self.items.remove(ix);
        self.mru.retain(|k| k != key);
        if self.active.as_ref() == Some(key) {
            // The most recently used remaining tab; without history the
            // right neighbour, else the left one.
            let next = self
                .mru
                .iter()
                .find(|k| self.position(k).is_some())
                .cloned()
                .or_else(|| {
                    self.items
                        .get(ix)
                        .or_else(|| ix.checked_sub(1).and_then(|i| self.items.get(i)))
                        .map(Tab::key)
                });
            if let Some(next) = &next {
                self.touch(next.clone());
            }
            self.active = next;
        }
        Some(tab)
    }

    fn promote(&mut self, draft_id: &str, conversation_id: &str) {
        let key = TabKey::Draft(draft_id.to_string());
        let Some(ix) = self.position(&key) else {
            return self.open_conversation(conversation_id);
        };
        let new = TabKey::Conversation(conversation_id.to_string());
        let was_active = self.active.as_ref() == Some(&key);
        let at = self.mru.iter().position(|k| k == &key);
        self.mru.retain(|k| k != &key);
        if self.has_conversation(conversation_id) {
            // Already open elsewhere: keep that one, drop the draft.
            self.items.remove(ix);
        } else {
            self.items[ix] = Tab::Conversation(conversation_id.to_string());
            self.mru.retain(|k| k != &new);
            self.mru
                .insert(at.unwrap_or(0).min(self.mru.len()), new.clone());
        }
        if was_active {
            self.active = Some(new);
        }
    }
}

/// What is persisted of a tab. Drafts keep only their id and profile; their
/// text is saved separately.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SavedTab {
    Conversation {
        id: String,
    },
    Draft {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
    },
    Diagram {
        id: String,
        title: String,
        source: String,
    },
    LaunchOutput {
        id: String,
    },
    Command {
        id: String,
        #[serde(rename = "conversationId")]
        conversation_id: String,
        command: String,
    },
    GitDiff {
        repo: String,
        path: String,
        staged: bool,
    },
    PullRequest {
        repo: String,
        number: u64,
    },
    Issue {
        repo: String,
        number: u64,
    },
    File {
        #[serde(rename = "projectId")]
        project_id: String,
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display: Option<DisplayMode>,
    },
    /// Its project is the session's.
    Settings {
        page: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
    },
}

impl SavedTab {
    fn key(&self, project: &str) -> TabKey {
        match self {
            SavedTab::Settings { .. } => TabKey::Settings(SettingsTab::id_for(
                (!project.is_empty()).then_some(project),
            )),
            SavedTab::Conversation { id } => TabKey::Conversation(id.clone()),
            SavedTab::Draft { id, .. } => TabKey::Draft(id.clone()),
            SavedTab::Diagram { id, .. } => TabKey::Diagram(id.clone()),
            SavedTab::LaunchOutput { id } => TabKey::LaunchOutput(id.clone()),
            SavedTab::Command { id, .. } => TabKey::Command(id.clone()),
            SavedTab::PullRequest { repo, number } => TabKey::PullRequest(
                PullRequestTab {
                    repo: repo.clone(),
                    number: *number,
                }
                .id(),
            ),
            SavedTab::Issue { repo, number } => TabKey::Issue(
                IssueTab {
                    repo: repo.clone(),
                    number: *number,
                }
                .id(),
            ),
            SavedTab::File {
                project_id, path, ..
            } => TabKey::File(FileTab::new(project_id.clone(), path.clone(), None).id()),
            SavedTab::GitDiff { repo, path, staged } => TabKey::GitDiff(
                GitDiffTab {
                    repo: repo.clone(),
                    path: path.clone(),
                    staged: *staged,
                }
                .id(),
            ),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    pub tabs: Vec<SavedTab>,
    #[serde(default)]
    pub active: Option<usize>,
    /// Indices into `tabs`, most recently used first.
    #[serde(default)]
    pub mru: Vec<usize>,
}

/// Every project's session, keyed by project id.
pub type SavedTabs = std::collections::BTreeMap<String, SavedSession>;

/// The tabs of every project; the accessors act on the current project's
/// session.
#[derive(Default)]
pub struct Tabs {
    sessions: HashMap<String, Session>,
    /// The project whose session is shown; empty before one is selected.
    current: String,
    /// Grows whenever a tab is opened or activated, but not when another
    /// project's tabs are shown or saved tabs come back.
    opened: u64,
}

impl Tabs {
    fn session(&self) -> Option<&Session> {
        self.sessions.get(&self.current)
    }

    fn session_mut(&mut self) -> &mut Session {
        self.sessions.entry(self.current.clone()).or_default()
    }

    fn opening(&mut self) -> &mut Session {
        self.opened += 1;
        self.session_mut()
    }

    /// Changes whenever a tab was opened or activated.
    pub fn opened(&self) -> u64 {
        self.opened
    }

    /// Shows `project_id`'s session (an empty one when it has no tabs).
    pub fn select_project(&mut self, project_id: &str) {
        self.current = project_id.to_string();
    }

    /// Drops a project's session (the project was removed): its conversations,
    /// drafts and other tabs are gone.
    pub fn remove_project(&mut self, project_id: &str) {
        self.sessions.remove(project_id);
        if self.current == project_id {
            self.current.clear();
        }
    }

    pub fn items(&self) -> &[Tab] {
        self.session().map_or(&[], |s| &s.items)
    }

    pub fn active(&self) -> Option<&TabKey> {
        self.session()?.active.as_ref()
    }

    pub fn active_conversation(&self) -> Option<&str> {
        match self.active() {
            Some(TabKey::Conversation(id)) => Some(id),
            _ => None,
        }
    }

    pub fn active_draft(&self) -> Option<&DraftTab> {
        match self.active() {
            Some(TabKey::Draft(id)) => self.draft(id),
            _ => None,
        }
    }

    /// A draft of any project.
    pub fn draft(&self, id: &str) -> Option<&DraftTab> {
        self.sessions.values().find_map(|s| s.draft(id))
    }

    /// The drafts open in any project.
    pub fn draft_ids(&self) -> Vec<String> {
        self.sessions
            .values()
            .flat_map(|s| &s.items)
            .filter_map(|t| match t {
                Tab::Draft(d) => Some(d.id.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn draft_mut(&mut self, id: &str) -> Option<&mut DraftTab> {
        self.sessions
            .values_mut()
            .flat_map(|s| s.items.iter_mut())
            .find_map(|t| match t {
                Tab::Draft(d) if d.id == id => Some(d),
                _ => None,
            })
    }

    /// Conversation ids open in `project_id`'s session.
    pub fn conversations_of(&self, project_id: &str) -> Vec<String> {
        self.sessions.get(project_id).map_or_else(Vec::new, |s| {
            s.items
                .iter()
                .filter_map(|t| match t {
                    Tab::Conversation(id) => Some(id.clone()),
                    Tab::Draft(_)
                    | Tab::Diagram(_)
                    | Tab::LaunchOutput(_)
                    | Tab::Command(_)
                    | Tab::GitDiff(_)
                    | Tab::PullRequest(_)
                    | Tab::Issue(_)
                    | Tab::File(_)
                    | Tab::Compare(_)
                    | Tab::RequestPreview(_)
                    | Tab::ToolCall(_)
                    | Tab::History(_)
                    | Tab::Logs
                    | Tab::Settings(_) => None,
                })
                .collect()
        })
    }

    pub fn position(&self, key: &TabKey) -> Option<usize> {
        self.session()?.position(key)
    }

    /// Opens a diagram in the current project (unless already open) and
    /// activates it.
    pub fn open_diagram(&mut self, diagram: DiagramTab) {
        self.opening().open_diagram(diagram);
    }

    /// The active tab's diagram, if it is one.
    pub fn active_diagram(&self) -> Option<&DiagramTab> {
        let session = self.session()?;
        match session.active.as_ref()? {
            TabKey::Diagram(id) => session.items.iter().find_map(|t| match t {
                Tab::Diagram(d) if &d.id == id => Some(d),
                _ => None,
            }),
            _ => None,
        }
    }

    /// Opens a file in the current project (unless already open) and
    /// activates it.
    pub fn open_file(&mut self, file: FileTab) {
        self.opening().open_file(file);
    }

    /// Opens a tool call in the current project (unless already open) and
    /// activates it.
    pub fn open_tool_call(&mut self, call: ToolCallTab) {
        self.opening().open_tool_call(call);
    }

    /// Opens a conversation's branches next to its own tab (unless already
    /// open) and activates them.
    pub fn open_history(&mut self, conversation_id: &str) {
        self.opening().open_history(conversation_id);
    }

    /// Opens (or finds) the application logs tab and activates it.
    pub fn open_logs(&mut self) {
        self.opening().open_logs();
    }

    /// Keeps a preview tab open; `false` when it was not a preview.
    pub fn keep(&mut self, key: &TabKey) -> bool {
        self.session_mut().keep(key)
    }

    /// Whether the next file or tool call opened replaces the tab.
    pub fn is_preview(&self, key: &TabKey) -> bool {
        self.items().iter().any(|tab| match tab {
            Tab::File(FileTab { preview, .. }) | Tab::ToolCall(ToolCallTab { preview, .. }) => {
                *preview && tab.key() == *key
            }
            _ => false,
        })
    }

    /// The active tab's file, if it is one.
    pub fn active_file(&self) -> Option<&FileTab> {
        let TabKey::File(id) = self.active()? else {
            return None;
        };
        self.session()?.items.iter().find_map(|t| match t {
            Tab::File(f) if &f.id() == id => Some(f),
            _ => None,
        })
    }

    /// Stores the view of a file tab; `false` when nothing changed.
    pub fn set_file_display(&mut self, key: &TabKey, display: DisplayMode) -> bool {
        let Some(session) = self.sessions.get_mut(&self.current) else {
            return false;
        };
        session.items.iter_mut().any(|t| match t {
            Tab::File(f) if &TabKey::File(f.id()) == key && f.display != Some(display) => {
                f.display = Some(display);
                true
            }
            _ => false,
        })
    }

    /// Opens or focuses the current project's Settings tab. `location`
    /// (page, item, section) moves it there; without one it stays put.
    pub fn open_settings(&mut self, location: Option<(String, Option<String>, Option<String>)>) {
        let project_id = (!self.current.is_empty()).then(|| self.current.clone());
        let key = TabKey::Settings(SettingsTab::id_for(project_id.as_deref()));
        if self.position(&key).is_none() {
            self.opening().items.push(Tab::Settings(SettingsTab {
                project_id,
                page: crate::settings::pages::DEFAULT_PAGE.to_string(),
                ..Default::default()
            }));
        }
        if let Some((page, item, section)) = location
            && let Some(tab) = self.settings_mut(key.id())
        {
            (tab.page, tab.item, tab.section) = (page, item, section);
            tab.seq += 1;
        }
        // Also when it was open: the phone shows a tab once it is opened.
        self.opening().activate(key);
    }

    /// The Settings tabs of every project.
    /// The conversations with a tab, in any project (in project order, so
    /// the list is stable).
    pub fn all_conversations(&self) -> Vec<String> {
        let mut projects: Vec<&String> = self.sessions.keys().collect();
        projects.sort();
        projects
            .into_iter()
            .flat_map(|project| self.conversations_of(project))
            .collect()
    }

    pub fn all_settings(&self) -> impl Iterator<Item = &SettingsTab> {
        self.sessions.values().flat_map(|s| {
            s.items.iter().filter_map(|t| match t {
                Tab::Settings(settings) => Some(settings),
                _ => None,
            })
        })
    }

    pub fn settings(&self, id: &str) -> Option<&SettingsTab> {
        self.all_settings().find(|s| s.id() == id)
    }

    fn settings_mut(&mut self, id: &str) -> Option<&mut SettingsTab> {
        self.sessions
            .values_mut()
            .flat_map(|s| s.items.iter_mut())
            .find_map(|t| match t {
                Tab::Settings(settings) if settings.id() == id => Some(settings),
                _ => None,
            })
    }

    /// Records the page its view shows.
    pub fn set_settings_location(&mut self, id: &str, page: &str, item: Option<String>) {
        if let Some(tab) = self.settings_mut(id) {
            (tab.page, tab.item, tab.section) = (page.to_string(), item, None);
        }
    }

    /// The file tabs of every project.
    pub fn all_files(&self) -> impl Iterator<Item = &FileTab> {
        self.sessions.values().flat_map(|s| {
            s.items.iter().filter_map(|t| match t {
                Tab::File(f) => Some(f),
                _ => None,
            })
        })
    }

    /// The file tabs of the current project.
    pub fn files(&self) -> impl Iterator<Item = &FileTab> {
        self.items().iter().filter_map(|t| match t {
            Tab::File(f) => Some(f),
            _ => None,
        })
    }

    /// Opens a launch entry's output in the current project (unless already
    /// open) and activates it, showing `run_id` when given.
    pub fn open_launch_output(&mut self, id: &str, run_id: Option<String>) {
        self.opening().open_launch_output(id, run_id);
    }

    /// Opens a background command's output in the current project (unless
    /// already open) and activates it.
    pub fn open_command(&mut self, tab: CommandTab) {
        self.opening().open_command(tab);
    }

    /// The command tab of `id`, in any project.
    pub fn command(&self, id: &str) -> Option<&CommandTab> {
        self.sessions.values().find_map(|s| {
            s.items.iter().find_map(|t| match t {
                Tab::Command(c) if c.id == id => Some(c),
                _ => None,
            })
        })
    }

    /// The active tab's command, if it is one.
    pub fn active_command(&self) -> Option<&CommandTab> {
        match self.active()? {
            TabKey::Command(id) => self.command(id),
            _ => None,
        }
    }

    /// Opens a file's comparison in the current project (unless already
    /// open) and activates it.
    pub fn open_compare(&mut self, compare: CompareTab) {
        self.opening().open_compare(compare);
    }

    /// Opens a next-request preview in the current project, replacing the
    /// snapshot of an open preview for the same source, and activates it.
    pub fn open_request_preview(&mut self, tab: RequestPreviewTab) {
        self.opening().open_request_preview(tab);
    }

    /// The active tab's request preview, if it is one.
    pub fn active_request_preview(&self) -> Option<&RequestPreviewTab> {
        let TabKey::RequestPreview(id) = self.active()? else {
            return None;
        };
        self.session()?.items.iter().find_map(|t| match t {
            Tab::RequestPreview(preview) if &preview.id() == id => Some(preview),
            _ => None,
        })
    }

    /// Switches a preview between its system prompt and tool definitions;
    /// `false` when nothing changed.
    pub fn set_request_preview_section(&mut self, id: &str, section: PreviewSection) -> bool {
        for session in self.sessions.values_mut() {
            for tab in &mut session.items {
                if let Tab::RequestPreview(preview) = tab
                    && preview.id() == id
                    && preview.section != section
                {
                    preview.section = section;
                    return true;
                }
            }
        }
        false
    }

    /// Opens a file's diff in the current project (unless already open) and
    /// activates it.
    pub fn open_git_diff(&mut self, diff: GitDiffTab) {
        self.opening().open_git_diff(diff);
    }

    /// The launch tab of entry `id`, in any project.
    pub fn launch_output(&self, id: &str) -> Option<&LaunchOutputTab> {
        self.sessions.values().find_map(|s| {
            s.items.iter().find_map(|t| match t {
                Tab::LaunchOutput(l) if l.id == id => Some(l),
                _ => None,
            })
        })
    }

    /// The active tab's launch entry, if it is one.
    pub fn active_launch_output(&self) -> Option<&LaunchOutputTab> {
        match self.active()? {
            TabKey::LaunchOutput(id) => self.launch_output(id),
            _ => None,
        }
    }

    /// Opens a pull request in the current project (unless already open)
    /// and activates it.
    pub fn open_pull_request(&mut self, pr: PullRequestTab) {
        self.opening().open_pull_request(pr);
    }

    /// The pull requests open in the current project: (repo, number).
    pub fn pull_requests(&self) -> Vec<(String, u64)> {
        self.items()
            .iter()
            .filter_map(|t| match t {
                Tab::PullRequest(pr) => Some((pr.repo.clone(), pr.number)),
                _ => None,
            })
            .collect()
    }

    /// The active tab's pull request, if it is one.
    pub fn active_pull_request(&self) -> Option<(String, u64)> {
        let TabKey::PullRequest(id) = self.active()? else {
            return None;
        };
        self.items().iter().find_map(|t| match t {
            Tab::PullRequest(pr) if &pr.id() == id => Some((pr.repo.clone(), pr.number)),
            _ => None,
        })
    }

    /// As [`Self::open_pull_request`], for an issue.
    pub fn open_issue(&mut self, issue: IssueTab) {
        self.opening().open_issue(issue);
    }

    /// The issues open in the current project: (repo, number).
    pub fn issues(&self) -> Vec<(String, u64)> {
        self.items()
            .iter()
            .filter_map(|t| match t {
                Tab::Issue(issue) => Some((issue.repo.clone(), issue.number)),
                _ => None,
            })
            .collect()
    }

    /// The active tab's git diff, if it is one.
    pub fn active_git_diff(&self) -> Option<&GitDiffTab> {
        let TabKey::GitDiff(id) = self.active()? else {
            return None;
        };
        self.session()?.items.iter().find_map(|t| match t {
            Tab::GitDiff(d) if &d.id() == id => Some(d),
            _ => None,
        })
    }

    /// Makes the launch tab of entry `id` show `run_id`.
    pub fn show_launch_run(&mut self, id: &str, run_id: &str) {
        for session in self.sessions.values_mut() {
            for tab in &mut session.items {
                if let Tab::LaunchOutput(l) = tab
                    && l.id == id
                {
                    l.run_id = Some(run_id.to_string());
                }
            }
        }
    }

    /// Opens a conversation in the current project (appended unless already
    /// open) and activates it.
    pub fn open_conversation(&mut self, id: &str) {
        self.opening().open_conversation(id);
    }

    /// Appends a draft to its project's session. It becomes active when that
    /// is the current project.
    pub fn open_draft(&mut self, draft: DraftTab) {
        self.opened += 1;
        let project = draft.project_id.clone();
        let key = TabKey::Draft(draft.id.clone());
        let session = self.sessions.entry(project.clone()).or_default();
        session.items.push(Tab::Draft(draft));
        session.activate(key);
        if self.current.is_empty() {
            self.current = project;
        }
    }

    /// Activates a tab of the current project; `false` when there is none
    /// for `key`.
    pub fn activate(&mut self, key: &TabKey) -> bool {
        let open = self.position(key).is_some();
        if open {
            self.opening().activate(key.clone());
        }
        open
    }

    /// Closes a tab of the current project. When it was active, the most
    /// recently used remaining tab becomes active. Returns the removed tab.
    pub fn close(&mut self, key: &TabKey) -> Option<Tab> {
        self.sessions.get_mut(&self.current)?.close(key)
    }

    /// Closes a conversation in every project (it was deleted).
    pub fn close_conversation_everywhere(&mut self, id: &str) {
        for session in self.sessions.values_mut() {
            session.close(&TabKey::History(id.to_string()));
            session.close(&TabKey::Conversation(id.to_string()));
        }
    }

    /// The draft became `conversation_id`: the conversation takes its place
    /// in the strip of the draft's own project, and its active state.
    pub fn promote(&mut self, draft_id: &str, conversation_id: &str) {
        let owner = self
            .sessions
            .iter()
            .find(|(_, s)| s.draft(draft_id).is_some())
            .map(|(p, _)| p.clone());
        match owner {
            Some(project) => self
                .sessions
                .get_mut(&project)
                .expect("found above")
                .promote(draft_id, conversation_id),
            None => self.open_conversation(conversation_id),
        }
    }

    /// Moves a tab of the current project to `to`, an index in the current
    /// order (the slot it is dropped before).
    pub fn move_tab(&mut self, key: &TabKey, to: usize) {
        let Some(session) = self.sessions.get_mut(&self.current) else {
            return;
        };
        let Some(from) = session.position(key) else {
            return;
        };
        let tab = session.items.remove(from);
        let to = if from < to { to - 1 } else { to };
        let to = to.min(session.items.len());
        session.items.insert(to, tab);
    }

    /// Swaps the tab at `key` with its neighbour `delta` slots away (−1 or 1).
    /// `false` when it is already at that edge.
    pub fn shift_tab(&mut self, key: &TabKey, delta: isize) -> bool {
        let Some(session) = self.sessions.get_mut(&self.current) else {
            return false;
        };
        let Some(from) = session.position(key) else {
            return false;
        };
        let to = from as isize + delta;
        if to < 0 || to as usize >= session.items.len() {
            return false;
        }
        session.items.swap(from, to as usize);
        true
    }

    /// The keys of the tabs left of `key`, in order.
    pub fn keys_left_of(&self, key: &TabKey) -> Vec<TabKey> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let Some(at) = session.position(key) else {
            return Vec::new();
        };
        session.items[..at].iter().map(Tab::key).collect()
    }

    /// The keys of the tabs right of `key`, in order.
    pub fn keys_right_of(&self, key: &TabKey) -> Vec<TabKey> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let Some(at) = session.position(key) else {
            return Vec::new();
        };
        session.items[at + 1..].iter().map(Tab::key).collect()
    }

    /// The keys of every tab except `key`, in order.
    pub fn keys_except(&self, key: &TabKey) -> Vec<TabKey> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        if session.position(key).is_none() {
            return Vec::new();
        }
        session
            .items
            .iter()
            .map(Tab::key)
            .filter(|k| k != key)
            .collect()
    }

    /// What to persist: sessions with at least one tab.
    pub fn snapshot(&self) -> SavedTabs {
        self.sessions
            .iter()
            .filter(|(project, s)| !project.is_empty() && !s.items.is_empty())
            .map(|(project, s)| {
                // A comparison needs its open file's text and a request
                // preview needs a live composer: neither is restored.
                let kept: Vec<&Tab> = s
                    .items
                    .iter()
                    .filter(|t| {
                        !matches!(
                            t,
                            Tab::Compare(_)
                                | Tab::RequestPreview(_)
                                | Tab::ToolCall(_)
                                | Tab::History(_)
                                | Tab::Logs
                        )
                    })
                    .collect();
                let index = |key: &TabKey| kept.iter().position(|t| &t.key() == key);
                let tabs = kept
                    .iter()
                    .map(|t| match t {
                        Tab::Conversation(id) => SavedTab::Conversation { id: id.clone() },
                        Tab::Draft(d) => SavedTab::Draft {
                            id: d.id.clone(),
                            profile: d.profile.clone(),
                        },
                        Tab::Diagram(d) => SavedTab::Diagram {
                            id: d.id.clone(),
                            title: d.title.clone(),
                            source: d.source.clone(),
                        },
                        Tab::LaunchOutput(l) => SavedTab::LaunchOutput { id: l.id.clone() },
                        Tab::Command(c) => SavedTab::Command {
                            id: c.id.clone(),
                            conversation_id: c.conversation_id.clone(),
                            command: c.command.clone(),
                        },
                        Tab::PullRequest(pr) => SavedTab::PullRequest {
                            repo: pr.repo.clone(),
                            number: pr.number,
                        },
                        Tab::Issue(issue) => SavedTab::Issue {
                            repo: issue.repo.clone(),
                            number: issue.number,
                        },
                        Tab::File(f) => SavedTab::File {
                            project_id: f.project_id.clone(),
                            path: f.path.clone(),
                            display: f.display,
                        },
                        Tab::GitDiff(d) => SavedTab::GitDiff {
                            repo: d.repo.clone(),
                            path: d.path.clone(),
                            staged: d.staged,
                        },
                        Tab::Settings(s) => SavedTab::Settings {
                            page: s.page.clone(),
                            item: s.item.clone(),
                        },
                        Tab::Compare(_)
                        | Tab::RequestPreview(_)
                        | Tab::ToolCall(_)
                        | Tab::History(_)
                        | Tab::Logs => {
                            unreachable!("filtered out above")
                        }
                    })
                    .collect();
                let saved = SavedSession {
                    tabs,
                    active: s.active.as_ref().and_then(index),
                    mru: s.mru.iter().filter_map(index).collect(),
                };
                (project.clone(), saved)
            })
            .collect()
    }

    /// Adds the sessions of `saved` for projects without tabs yet, dropping
    /// stale entries: unknown projects, conversations `has_conversation` rejects, and drafts
    /// `has_draft` rejects (it also reports whether the draft holds text).
    pub fn restore(
        &mut self,
        saved: SavedTabs,
        has_project: impl Fn(&str) -> bool,
        has_conversation: impl Fn(&str, &str) -> bool,
        has_draft: impl Fn(&str) -> bool,
    ) {
        for (project, saved) in saved {
            // The session without a project holds only its Settings tab.
            let no_project = project.is_empty();
            if (!no_project && !has_project(&project)) || self.sessions.contains_key(&project) {
                continue;
            }
            let kept: Vec<&SavedTab> = saved
                .tabs
                .iter()
                .filter(|t| match t {
                    SavedTab::Settings { .. } => true,
                    _ if no_project => false,
                    SavedTab::Conversation { id } => has_conversation(&project, id),
                    SavedTab::Draft { id, .. } => has_draft(id),
                    // A launch entry that is gone closes its tab once the
                    // runs are known (`launch_output::LaunchOutputPane`).
                    SavedTab::Diagram { .. }
                    | SavedTab::LaunchOutput { .. }
                    | SavedTab::Command { .. }
                    | SavedTab::GitDiff { .. }
                    | SavedTab::File { .. }
                    | SavedTab::PullRequest { .. }
                    | SavedTab::Issue { .. } => true,
                })
                .collect();
            let mut seen = HashSet::new();
            let kept: Vec<&SavedTab> = kept
                .into_iter()
                .filter(|t| seen.insert(t.key(&project)))
                .collect();
            if kept.is_empty() {
                continue;
            }
            let mut session = Session::default();
            for tab in &kept {
                session.items.push(match tab {
                    SavedTab::Settings { page, item } => Tab::Settings(SettingsTab {
                        project_id: (!no_project).then(|| project.clone()),
                        page: page.clone(),
                        item: item.clone(),
                        section: None,
                        seq: 0,
                    }),
                    SavedTab::Conversation { id } => Tab::Conversation(id.clone()),
                    SavedTab::Draft { id, profile } => Tab::Draft(DraftTab {
                        id: id.clone(),
                        project_id: project.clone(),
                        profile: profile.clone(),
                        has_text: true,
                    }),
                    SavedTab::Diagram { title, source, .. } => {
                        Tab::Diagram(DiagramTab::new(title.clone(), source.clone()))
                    }
                    SavedTab::LaunchOutput { id } => Tab::LaunchOutput(LaunchOutputTab {
                        id: id.clone(),
                        run_id: None,
                    }),
                    SavedTab::Command {
                        id,
                        conversation_id,
                        command,
                    } => Tab::Command(CommandTab {
                        id: id.clone(),
                        conversation_id: conversation_id.clone(),
                        command: command.clone(),
                    }),
                    SavedTab::PullRequest { repo, number } => Tab::PullRequest(PullRequestTab {
                        repo: repo.clone(),
                        number: *number,
                    }),
                    SavedTab::Issue { repo, number } => Tab::Issue(IssueTab {
                        repo: repo.clone(),
                        number: *number,
                    }),
                    SavedTab::File {
                        project_id,
                        path,
                        display,
                    } => Tab::File(FileTab {
                        project_id: project_id.clone(),
                        path: path.clone(),
                        line: None,
                        display: *display,
                        preview: false,
                    }),
                    SavedTab::GitDiff { repo, path, staged } => Tab::GitDiff(GitDiffTab {
                        repo: repo.clone(),
                        path: path.clone(),
                        staged: *staged,
                    }),
                });
            }
            let saved_key = |ix: usize| saved.tabs.get(ix).map(|t| t.key(&project));
            for key in saved.mru.iter().filter_map(|&ix| saved_key(ix)) {
                if session.position(&key).is_some() && !session.mru.contains(&key) {
                    session.mru.push(key);
                }
            }
            for tab in &session.items {
                if !session.mru.contains(&tab.key()) {
                    session.mru.push(tab.key());
                }
            }
            session.active = saved
                .active
                .and_then(saved_key)
                .filter(|k| session.position(k).is_some())
                .or_else(|| session.mru.first().cloned());
            self.sessions.insert(project, session);
        }
    }
}

#[cfg(test)]
#[path = "tests/tabs.rs"]
mod tests;
