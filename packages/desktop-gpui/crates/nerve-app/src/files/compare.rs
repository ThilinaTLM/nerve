//! A file's disk text against its unsaved draft, in a centre tab. Opened from
//! the changed-on-disk notice's Compare (`FileEvent::CompareRequested`): the
//! original is the file as the daemon has it now, the modified side is the
//! open tab's draft. The draft is followed live (after a short pause); the
//! disk text is read when the tab is opened and each time it is shown again.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window, div,
};
use nerve_client::contracts::FilesystemFileQuery;

use super::pane::FilePane;
use crate::diff_view::{DiffContent, DiffInput, DiffState, DiffView, DiffViewEvent};
use crate::store::Store;
use crate::tabs::CompareTab;

/// Pause after a keystroke before the diff is recomputed.
const FOLLOW_DELAY: Duration = Duration::from_millis(300);

/// The tab's title: `main.rs (disk ↔ unsaved)`.
pub fn title(tab: &CompareTab) -> String {
    format!("{} (disk \u{2194} unsaved)", tab.file_name())
}

pub struct ComparePane {
    tab: CompareTab,
    store: Entity<Store>,
    file: Entity<FilePane>,
    view: Entity<DiffView>,
    /// The file on disk, once read.
    disk: Option<String>,
    active: bool,
    load_task: Option<Task<()>>,
    follow_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ComparePane {
    pub fn new(
        tab: CompareTab,
        file: Entity<FilePane>,
        store: Entity<Store>,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.new(|cx| DiffView::new(format!("compare-{}", tab.id()), cx));
        let subscriptions = vec![
            cx.subscribe(&view, |this, _, event: &DiffViewEvent, cx| {
                if matches!(event, DiffViewEvent::Retry) {
                    this.load_disk(cx);
                }
            }),
            cx.observe(&file, |this, _, cx| this.follow(cx)),
        ];
        Self {
            tab,
            store,
            file,
            view,
            disk: None,
            active: false,
            load_task: None,
            follow_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// Showing the tab reads the disk again.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        let activated = active && !self.active;
        self.active = active;
        if activated {
            self.load_disk(cx);
        }
    }

    /// Reloads the disk side of the comparison (`Refresh` on its tab).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.disk = None;
        self.view
            .update(cx, |view, cx| view.set_state(DiffState::Loading, cx));
        self.load_disk(cx);
    }

    fn load_disk(&mut self, cx: &mut Context<Self>) {
        if self.disk.is_none() {
            self.view
                .update(cx, |view, cx| view.set_state(DiffState::Loading, cx));
        }
        let target = self.store.read(cx).daemon.clone();
        let query = FilesystemFileQuery {
            line: None,
            path: self.tab.path.clone(),
            project_id: self.tab.project_id.clone(),
        };
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { nerve_client::file_content(&target, &query) })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(response) => match response.text {
                    Some(text) if !response.truncated => {
                        this.disk = Some(text);
                        this.show(cx);
                    }
                    _ => this.fail("The file on disk can't be compared as text.".into(), cx),
                },
                Err(e) => this.fail(e.to_string().into(), cx),
            });
        }));
    }

    fn fail(&mut self, message: SharedString, cx: &mut Context<Self>) {
        self.disk = None;
        self.view
            .update(cx, |view, cx| view.set_state(DiffState::Error(message), cx));
    }

    /// The draft changed: recompute after a pause.
    fn follow(&mut self, cx: &mut Context<Self>) {
        if self.disk.is_none() {
            return;
        }
        self.follow_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLLOW_DELAY).await;
            let _ = this.update(cx, |this, cx| this.show(cx));
        }));
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let Some(disk) = self.disk.clone() else {
            return;
        };
        let draft = self.file.read(cx).draft_text(cx);
        let input = DiffInput {
            path: self.tab.path.clone(),
            content: DiffContent::Text {
                original: disk,
                modified: draft,
            },
            empty: "The file on disk matches your unsaved text".into(),
        };
        self.view
            .update(cx, |view, cx| view.set_state(DiffState::Content(input), cx));
    }
}

impl Render for ComparePane {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        div().size_full().min_h_0().child(self.view.clone())
    }
}
