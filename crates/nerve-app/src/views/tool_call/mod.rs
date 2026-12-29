//! One tool call in a centre tab: what ran, how it went, and the whole input
//! and output as the agent saw them. One page of sections that fold; the
//! heading scrolls away with it. Details come from `toolCall.getDetails`; the
//! lines cut from the agent's copy come from the stored output file.

mod input;
pub mod model;
mod rows;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    Global, InteractiveElement, IntoElement, KeyDownEvent, ListAlignment, ListOffset, ListState,
    ParentElement, Pixels, Render, ScrollEvent, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, list, prelude::FluentBuilder, px,
};
use nerve_client::contracts::{
    FilesystemFileQuery, ToolCallGetDetailsResult,
    ToolCallGetDetailsResultAgentProjectionItem as Projection,
};
use nerve_ui::components::{ScrollbarExt, SideScroll, SyntaxRole, code_width};
use nerve_ui::prelude::*;
use nerve_ui::selection::{Pointer, PointerHandler, PointerLayer, RowScope, set_current_row};
use serde_json::{Value, json};

use self::input::Input;
use self::model::{Format, Lines, Numbers, Output, Part, Row, SectionId, indent_json_lines};
use crate::hub::{DaemonAccess, Hub};
use crate::markdown::highlight::{highlighted, language_for_path};
use crate::transcript::rows::{RowKind, ToolRow};
use crate::views::row_select::{KeyAction, RowSelect, SelectRows, assemble};
use crate::views::transcript::tools::presentation::{
    PresentCtx, ToolPresentation, ToolView, present,
};

/// How far beyond the viewport rows are laid out.
const OVERDRAW: gpui::Pixels = px(600.);
/// How far an arrow key scrolls.
const KEY_STEP: gpui::Pixels = px(48.);

/// A tool call to show, as its card presents it.
#[derive(Clone)]
pub struct ToolCallSource {
    /// The daemon's tool call id.
    pub id: String,
    pub conversation_id: String,
    /// The conversation's working directory.
    pub cwd: SharedString,
    pub row: Rc<ToolRow>,
    pub pres: Rc<ToolPresentation>,
}

impl ToolCallSource {
    /// One line on what the call worked on: the start of a command or script,
    /// else the card's argument.
    pub fn detail(&self) -> String {
        match (&self.pres.view, &self.pres.primary) {
            (ToolView::Bash(_) | ToolView::Python(_) | ToolView::QuickScript(_), _) => {
                Input::new(&self.row, &self.pres, None).summary()
            }
            (_, Some(primary)) => primary.text.lines().next().unwrap_or_default().to_string(),
            (_, None) => String::new(),
        }
    }
}

type Opener = Rc<dyn Fn(ToolCallSource, &mut Window, &mut App)>;

/// Opens a call's tab. The workspace installs it; without one (previews,
/// tests) "See Details" does nothing.
pub struct ToolCallOpener(pub Opener);

impl Global for ToolCallOpener {}

pub fn open(source: ToolCallSource, window: &mut Window, cx: &mut App) {
    if let Some(opener) = cx.try_global::<ToolCallOpener>().map(|o| o.0.clone()) {
        opener(source, window, cx);
    }
}

enum Load {
    /// The call still runs: the page shows its live output.
    Running,
    Loading,
    Failed(String),
    Ready,
}

/// The lines the agent did not get.
enum Hidden {
    Closed,
    Loading,
    Failed(String),
    /// The file is larger than the daemon sends when `partial`.
    Open {
        lines: Lines,
        partial: bool,
    },
}

/// Highlighted ranges over a whole text.
type Spans = Vec<(Range<usize>, SyntaxRole)>;

pub struct ToolCallPane {
    hub: Entity<Hub>,
    project_id: String,
    source: ToolCallSource,
    load: Load,
    input: Input,
    output: Option<Output>,
    images: Vec<String>,
    raw: Option<Lines>,
    hidden: Hidden,
    /// Sections shown open.
    open: Vec<SectionId>,
    wrap: bool,
    /// Moves the output's lines while they do not wrap.
    side_scroll: SideScroll,
    /// The width of the output's widest line at a rem size.
    line_width: Option<(Pixels, Pixels)>,
    /// Show `quick_script` output's JSON lines indented.
    indent_json: bool,
    /// The agent's text, when some of its lines can be indented.
    indentable: Option<String>,
    /// The result's details, to lay the output out again.
    result: Value,
    rows: Vec<Row>,
    list: ListState,
    select: RowSelect<Row>,
    focus: FocusHandle,
    /// The syntax colours of the texts on screen, read once per frame.
    spans: RefCell<Vec<(Part, Spans)>>,
    _fetch: Option<Task<()>>,
    _file: Option<Task<()>>,
    _watch: Option<Subscription>,
}

struct PageRows<'a>(&'a [Row]);

impl SelectRows for PageRows<'_> {
    type Key = Row;

    fn key_at(&self, row: usize) -> Option<Row> {
        self.0.get(row).cloned()
    }

    fn row_of(&self, key: &Row) -> Option<usize> {
        self.0.iter().position(|row| row == key)
    }
}

impl ToolCallPane {
    pub fn new(
        hub: Entity<Hub>,
        project_id: String,
        source: ToolCallSource,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = Input::new(&source.row, &source.pres, None);
        let mut this = Self {
            hub,
            project_id,
            source,
            load: Load::Loading,
            input,
            output: None,
            images: Vec::new(),
            raw: None,
            hidden: Hidden::Closed,
            open: vec![SectionId::Input, SectionId::Output],
            wrap: true,
            side_scroll: SideScroll::default(),
            line_width: None,
            indent_json: true,
            indentable: None,
            result: Value::Null,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, OVERDRAW),
            select: RowSelect::new(),
            focus: cx.focus_handle().tab_stop(true),
            spans: RefCell::default(),
            _fetch: None,
            _file: None,
            _watch: None,
        };
        this.start(cx);
        this.update_rows();
        this
    }

    /// Loads the details of a settled call, or follows a running one.
    fn start(&mut self, cx: &mut Context<Self>) {
        if self.source.row.status.is_settled() {
            self._watch = None;
            self.fetch(cx);
            return;
        }
        self.load = Load::Running;
        self.show_live_output();
        let conversation = self
            .hub
            .read(cx)
            .conversation(&self.source.conversation_id, cx);
        if let Some(conversation) = conversation {
            let transcript = conversation.read(cx).transcript.clone();
            self._watch = Some(cx.observe(&transcript, |this, transcript, cx| {
                let id = Some(this.source.id.as_str());
                let row = transcript
                    .read(cx)
                    .transcript()
                    .rows()
                    .iter()
                    .rev()
                    .find_map(|row| match &row.kind {
                        RowKind::Tool(tool) if tool.record_id.as_deref() == id => Some(tool),
                        _ => None,
                    });
                if let Some(row) = row
                    && **row != *this.source.row
                {
                    let row = (**row).clone();
                    this.row_changed(row, cx);
                }
            }));
        }
    }

    fn row_changed(&mut self, row: ToolRow, cx: &mut Context<Self>) {
        let ctx = PresentCtx {
            cwd: &self.source.cwd,
            queued_visible: true,
            extension: None,
        };
        self.source.pres = Rc::new(present(&row, &ctx));
        self.source.row = Rc::new(row);
        if self.source.row.status.is_settled() {
            self.input = Input::new(&self.source.row, &self.source.pres, None);
            self._watch = None;
            self.fetch(cx);
        } else {
            self.show_live_output();
        }
        self.update_rows();
        cx.notify();
    }

    fn show_live_output(&mut self) {
        let text = match &self.source.pres.view {
            ToolView::Bash(view) => view.output.as_str(),
            ToolView::Python(view) => view.output.as_str(),
            ToolView::QuickScript(view) => view.output.as_str(),
            _ => "",
        };
        self.output = (!text.trim().is_empty())
            .then(|| Output::new(text, Format::Terminal, Numbers::Off, |_| false));
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
            self.load = Load::Failed("Not connected to the backend.".into());
            return;
        };
        let request =
            access.tool_call_details(self.source.conversation_id.clone(), self.source.id.clone());
        self._fetch = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(details) => this.loaded(details),
                    Err(e) => this.load = Load::Failed(e.to_string()),
                }
                this.update_rows();
                cx.notify();
            })
            .ok();
        }));
    }

    fn loaded(&mut self, details: ToolCallGetDetailsResult) {
        let row = &self.source.row;
        let result = details.result.details.clone().unwrap_or(Value::Null);
        self.input = Input::new(row, &self.source.pres, Some(&result));
        self.images = details
            .agent_projection
            .iter()
            .filter_map(|item| match item {
                Projection::Image { asset_id, .. } => Some(asset_id.clone()),
                Projection::Text { .. } => None,
            })
            .collect();
        let text = agent_text(&details.agent_projection);
        let indented = matches!(self.source.pres.view, ToolView::QuickScript(_))
            .then(|| indent_json_lines(&text))
            .flatten();
        let (format, numbers) = output_format(&self.source.pres.view, &result);
        let shown = match indented {
            Some(indented) => {
                self.indentable = Some(text.clone());
                if self.indent_json { indented } else { text }
            }
            None => text,
        };
        self.output = (!shown.trim().is_empty())
            .then(|| Output::new(&shown, format, numbers, |path| names_file(&result, path)));
        self.result = result;
        let raw = json!({
            "toolCallId": self.source.id,
            "tool": row.name,
            "arguments": row.arguments,
            "result": details.result,
        });
        let raw = serde_json::to_string_pretty(&raw).unwrap_or_default();
        self.raw = Some(Lines::new(&raw, Format::Code(Some("json".into()))));
        self.load = Load::Ready;
    }

    /// Indented JSON lines, or the output as the agent got it.
    fn toggle_indent_json(&mut self, cx: &mut Context<Self>) {
        let Some(text) = &self.indentable else {
            return;
        };
        self.indent_json = !self.indent_json;
        let shown = self
            .indent_json
            .then(|| indent_json_lines(text))
            .flatten()
            .unwrap_or_else(|| text.clone());
        let (format, numbers) = output_format(&self.source.pres.view, &self.result);
        let result = &self.result;
        self.output = Some(Output::new(&shown, format, numbers, |path| {
            names_file(result, path)
        }));
        // The lines the agent did not get belong to the text just replaced.
        self.hidden = Hidden::Closed;
        self.update_rows();
        cx.notify();
    }

    /// Shows or hides the lines the agent did not get.
    fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        if matches!(self.hidden, Hidden::Open { .. }) {
            self.hidden = Hidden::Closed;
            self.update_rows();
            cx.notify();
            return;
        }
        let cut = self.output.as_ref().and_then(|output| output.cut.clone());
        let access = cx.try_global::<DaemonAccess>().cloned();
        let (Some(cut), Some(access)) = (cut, access) else {
            return;
        };
        let Some(path) = cut.path.clone() else {
            return;
        };
        let query = FilesystemFileQuery {
            line: None,
            path,
            project_id: self.project_id.clone(),
        };
        self.hidden = Hidden::Loading;
        cx.notify();
        self._file = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let file = nerve_client::file_content(&access.target, &query).await?;
                    let Some(text) = file.text else {
                        anyhow::bail!("the output is not text");
                    };
                    let lines = model::hidden_lines(&text, &cut, Format::Terminal);
                    let partial = lines.len() < cut.hidden();
                    anyhow::Ok(Hidden::Open { lines, partial })
                })
                .await;
            this.update(cx, |this, cx| {
                this.hidden = result.unwrap_or_else(|e| Hidden::Failed(format!("{e:#}")));
                this.update_rows();
                cx.notify();
            })
            .ok();
        }));
    }

    fn toggle_section(&mut self, id: SectionId, cx: &mut Context<Self>) {
        match self.open.iter().position(|open| *open == id) {
            Some(ix) => {
                self.open.remove(ix);
            }
            None => self.open.push(id),
        }
        self.update_rows();
        cx.notify();
    }

    fn is_open(&self, id: SectionId) -> bool {
        self.open.contains(&id)
    }

    fn lines(&self, part: Part) -> Option<&Lines> {
        match part {
            Part::Input => self.input.lines.as_ref(),
            Part::Before => self.output.as_ref().map(|output| &output.before),
            Part::After => self.output.as_ref()?.after.as_ref(),
            Part::Hidden => match &self.hidden {
                Hidden::Open { lines, .. } => Some(lines),
                _ => None,
            },
            Part::Raw => self.raw.as_ref(),
        }
    }

    fn update_rows(&mut self) {
        self.line_width = None;
        let rows = self.page_rows();
        let old = std::mem::replace(&mut self.rows, rows);
        if let Some((range, count)) = model::changed(&old, &self.rows) {
            self.list.splice(range, count);
        }
    }

    fn page_rows(&self) -> Vec<Row> {
        let part = |rows: &mut Vec<Row>, part: Part| {
            let count = self.lines(part).map_or(0, Lines::len);
            rows.extend((0..count).map(|ix| Row::Line(part, ix)));
        };
        let mut rows = vec![Row::Heading, Row::Section(SectionId::Input)];
        if self.is_open(SectionId::Input) {
            part(&mut rows, Part::Input);
            rows.extend((0..self.input.fields.len()).map(Row::Field));
            if rows.len() == 2 {
                rows.push(Row::Note("No arguments."));
            }
        }
        rows.push(Row::Section(SectionId::Output));
        if self.is_open(SectionId::Output) {
            match &self.load {
                Load::Loading if self.output.is_none() => rows.push(Row::Loading),
                Load::Failed(_) => rows.push(Row::Failed),
                Load::Ready if self.output.is_none() && self.images.is_empty() => {
                    rows.push(Row::Note("The agent received no output."));
                }
                _ => {}
            }
            if let Some(output) = &self.output {
                // A cut at the start leaves an empty text before it.
                if output.cut.is_none() || !output.before.text.is_empty() {
                    part(&mut rows, Part::Before);
                }
                if output.cut.is_some() {
                    rows.push(Row::Cut);
                    part(&mut rows, Part::Hidden);
                    if matches!(self.hidden, Hidden::Open { partial: true, .. }) {
                        rows.push(Row::Note(
                            "The output is too large to show the rest of these lines.",
                        ));
                    }
                }
                part(&mut rows, Part::After);
            }
            if matches!(self.load, Load::Running) {
                rows.push(Row::Note("The call is still running."));
            }
            rows.extend(self.images.iter().cloned().map(Row::Image));
        }
        if self.raw.is_some() {
            rows.push(Row::Section(SectionId::Raw));
            if self.is_open(SectionId::Raw) {
                part(&mut rows, Part::Raw);
            }
        }
        rows
    }

    /// What a section's copy button copies: all of it, also while folded.
    fn section_text(&self, id: SectionId) -> String {
        match id {
            SectionId::Input => self.input.text(),
            SectionId::Output => [Part::Before, Part::Hidden, Part::After]
                .into_iter()
                .filter_map(|part| self.lines(part))
                .map(|lines| lines.text.trim_end_matches('\n'))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            SectionId::Raw => (self.raw.as_ref()).map_or(String::new(), |raw| raw.text.clone()),
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let range = self.select.range(&PageRows(&self.rows))?;
        let texts: Vec<(usize, &str)> = (range.start.row..=range.end.row)
            .filter_map(|ix| match self.rows.get(ix)? {
                Row::Line(part, line) => Some((ix, self.lines(*part)?.line(*line))),
                Row::Field(field) => Some((ix, self.input.fields.get(*field)?.value.as_str())),
                _ => None,
            })
            .collect();
        let text = assemble(&texts, &range);
        (!text.is_empty()).then_some(text)
    }

    fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let outcome = self.select.pointer(event, &PageRows(&self.rows));
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    fn key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        match self.select.key(&event.keystroke) {
            Some(KeyAction::Clear) => {
                self.select.clear();
                cx.notify();
                return cx.stop_propagation();
            }
            Some(KeyAction::Copy) => {
                if let Some(text) = self.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    cx.stop_propagation();
                }
                return;
            }
            None => {}
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        let page = self.list.viewport_bounds().size.height * 0.9;
        match event.keystroke.key.as_str() {
            "up" => self.list.scroll_by(-KEY_STEP),
            "down" => self.list.scroll_by(KEY_STEP),
            "pageup" => self.list.scroll_by(-page),
            "pagedown" => self.list.scroll_by(page),
            // On a button inside the page, Space presses it.
            "space" if self.focus.is_focused(window) => self.list.scroll_by(page),
            "home" => self.list.scroll_to(ListOffset::default()),
            "end" => self.list.scroll_to_end(),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    /// Tells the side scroll how wide the output's lines are.
    fn measure_lines(&mut self, window: &Window) {
        let rem = window.rem_size();
        if self.line_width.is_some_and(|(at, _)| at == rem) {
            return;
        }
        let lines = [Part::Before, Part::Hidden, Part::After]
            .into_iter()
            .filter_map(|part| self.lines(part))
            .flat_map(|lines| (0..lines.len()).map(|ix| lines.line(ix)));
        let width = code_width(lines, window);
        self.line_width = Some((rem, width));
        self.side_scroll.set_content_width(width);
    }

    /// Reads the syntax colours of the open texts from the cache.
    fn read_spans(&self, cx: &App) {
        let mut spans = self.spans.borrow_mut();
        spans.clear();
        for part in [Part::Input, Part::Before, Part::After, Part::Raw] {
            if let Some(lines) = self.lines(part)
                && let Format::Code(Some(language)) = &lines.format
                && let Some(found) = highlighted(&lines.text, language, cx)
            {
                spans.push((part, found.to_vec()));
            }
        }
    }
}

/// The text blocks the agent received, joined.
fn agent_text(items: &[Projection]) -> String {
    items
        .iter()
        .filter_map(|item| match item {
            Projection::Text { text, .. } => Some(text.as_str()),
            Projection::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Whether a result's details name `path` as a file of this call.
fn names_file(details: &Value, path: &str) -> bool {
    match details {
        Value::String(text) => text == path,
        Value::Array(items) => items.iter().any(|item| names_file(item, path)),
        Value::Object(fields) => fields.values().any(|value| names_file(value, path)),
        _ => false,
    }
}

fn output_format(view: &ToolView, details: &Value) -> (Format, Numbers) {
    match view {
        ToolView::Bash(_) | ToolView::Python(_) | ToolView::QuickScript(_) => {
            (Format::Terminal, Numbers::Process)
        }
        ToolView::Read(read) => {
            let language = read.path.as_deref().and_then(language_for_path);
            let range = |name: &str| {
                let value = details.pointer(&format!("/range/{name}"))?.as_u64()?;
                usize::try_from(value).ok()
            };
            let numbers = match (range("returnedStartLine"), range("returnedContentLines")) {
                (Some(first), Some(count)) => Numbers::File { first, count },
                _ => Numbers::Off,
            };
            (Format::Code(language.map(str::to_string)), numbers)
        }
        _ => (Format::Terminal, Numbers::Off),
    }
}

impl Focusable for ToolCallPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ToolCallPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.read_spans(cx);
        if !self.wrap {
            self.measure_lines(window);
        }
        self.select.frame(&PageRows(&self.rows), &self.list, window);
        let view = cx.weak_entity();
        let pointer: PointerHandler = Rc::new(move |event, _, cx| {
            view.update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
        let rows = list(
            self.list.clone(),
            cx.processor(|this, ix: usize, _, cx| -> AnyElement {
                // Texts built while the row renders join the selection.
                let host = this.select.host.clone();
                set_current_row(cx, Some(RowScope { host, row: ix }));
                let element = this.render_row(ix, cx);
                set_current_row(cx, None);
                element
            }),
        )
        .size_full();
        let rows = PointerLayer::new(rows, pointer).host(self.select.host.clone());
        div()
            .id("tool-call")
            .role(gpui::Role::Document)
            .aria_label(format!("{} details", self.source.pres.name))
            .relative()
            .size_full()
            .min_h_0()
            .bg(cx.theme().colors.surface.editor)
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| this.key(event, window, cx)),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                if !this.wrap && this.side_scroll.wheel(event, window) {
                    cx.notify();
                }
            }))
            .child(rows)
            .vertical_scrollbar("tool-call-scrollbar", &self.list)
            .when(!self.wrap, |el| {
                el.horizontal_scrollbar("tool-call-side-scrollbar", &self.side_scroll)
            })
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
