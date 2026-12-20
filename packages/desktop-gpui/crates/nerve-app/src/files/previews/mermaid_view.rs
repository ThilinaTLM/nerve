//! A Mermaid file as a diagram (the Diagram tab's pan and zoom view over
//! `merman`'s SVG). The draft renders after a short pause. While it does not
//! parse, the last diagram that did stays and a notice shows the error, so
//! typing never blanks the view. Copy gives the SVG; full screen is the
//! Diagram tab's.

use std::time::Duration;

use gpui::{Context, ElementId, IntoElement, Render, SharedString, Task, Window};
use nerve_ui::components::FloatingNotice;

use super::chrome::Chrome;
use super::common;
use crate::mermaid::{Diagram, MermaidCanvas, diagram};

const DEBOUNCE: Duration = Duration::from_millis(150);

pub struct MermaidFileView {
    id: ElementId,
    /// The latest source, shown after [`DEBOUNCE`].
    source: SharedString,
    /// The source whose diagram is on screen: the newest that rendered.
    shown: Option<SharedString>,
    file_name: SharedString,
    chrome: Chrome,
    pending: Option<Task<()>>,
}

impl MermaidFileView {
    /// `file_name` is the stem of Save SVG's file name.
    pub fn new(source: &str, file_name: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            id: ElementId::NamedInteger("mermaid-file".into(), cx.entity_id().as_u64()),
            source: source.to_string().into(),
            shown: None,
            file_name: file_name.into(),
            chrome: Chrome::default(),
            pending: None,
        }
    }

    pub fn set_chrome(&mut self, chrome: Chrome, cx: &mut Context<Self>) {
        self.chrome = chrome;
        cx.notify();
    }

    /// Shows the draft `source` after a short pause.
    pub fn set_source(&mut self, source: &str, cx: &mut Context<Self>) {
        if self.source == source {
            return;
        }
        let source: SharedString = source.to_string().into();
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, cx| {
                this.pending = None;
                this.source = source;
                cx.notify();
            })
            .ok();
        }));
    }
}

impl Render for MermaidFileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut error = None;
        match diagram(&self.source, cx) {
            Diagram::Ready(_) => self.shown = Some(self.source.clone()),
            Diagram::Failed(message) => error = Some(message),
            Diagram::Rendering => {}
        }
        // The newest diagram that rendered; the current source itself until
        // one has (its own failure then fills the view).
        let source = match (&self.shown, &error) {
            (Some(shown), _) => shown.clone(),
            (None, _) => self.source.clone(),
        };
        let mut canvas = MermaidCanvas::new(self.id.clone(), source)
            .file_name(self.file_name.clone())
            .in_tab()
            .copy_svg();
        if let Some(item) = common::slot(&self.chrome.top_start, window, cx) {
            canvas = canvas.top_start(item);
        }
        if let Some(item) = common::slot(&self.chrome.top_end, window, cx) {
            canvas = canvas.top_end(item);
        }
        if let (Some(message), Some(_)) = (error, &self.shown) {
            canvas = canvas.notice(
                FloatingNotice::new((self.id.clone(), "error"), message.to_string()).warning(),
            );
        }
        canvas
    }
}
