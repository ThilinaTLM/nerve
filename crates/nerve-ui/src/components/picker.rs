//! `Picker`: a searchable, grouped list for popovers (model, agent,
//! permission, skills and sub-agent pickers), and `PickerTrigger`, the
//! toolbar button that opens one. Modelled on Zed's picker, without the
//! delegate: the owner sets sections of [`PickerItem`]s and subscribes to
//! [`PickerEvent`].

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Rems, Render, RenderOnce, Role, ScrollHandle, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Subscription, UniformListScrollHandle, Window,
    div, prelude::FluentBuilder, px, rems, svg, uniform_list,
};

use crate::components::{
    BUTTON_GROUP, Badge, ButtonLike, Checkbox, Divider, GroupLabel, IconButton, PanelHeader, Radio,
    Scrollbar, SearchField, StatusDot, Switch,
};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::motion::Spinner;
use crate::style::{ControlSize, IconSize, StyledExt, TextRole};
use crate::text_area::{NavKey, TextArea, TextAreaEvent};
use crate::theme::{ActiveTheme, Tone};

/// The web popover's height cap (`max-h` 32rem); the list takes what the
/// header, search field and footer leave.
const PANEL_MAX_HEIGHT: f32 = 32.;
/// Header row, search field with its bottom padding, and footer, in rems.
const HEADER_HEIGHT: f32 = 2.;
const SEARCH_HEIGHT: f32 = 2.25;
const FOOTER_HEIGHT: f32 = 3.;
/// A virtualized row (item, header or switch) in rems, plus the 1px gap
/// the non-virtualized list puts between rows.
fn virtual_row_height() -> f32 {
    if crate::phone::touch_sizes() {
        crate::phone::row_height().0
    } else {
        1.75
    }
}

type RenderSlot = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement + 'static>;

type BuildTile = dyn Fn(gpui::Rems, &mut App) -> AnyElement + 'static;

/// Builds a row's leading tile at the given size.
#[derive(Clone)]
pub struct PickerTile(Rc<BuildTile>);

impl std::fmt::Debug for PickerTile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PickerTile")
    }
}

/// What a row of a multi-mode picker draws before its label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerMark {
    /// A check mark: the row is on or off by itself.
    #[default]
    Check,
    /// A radio mark: one of its section is on.
    Radio,
    /// None: the row does something. Its icon takes the mark's place.
    Action,
}

/// One row of a [`Picker`].
#[derive(Clone, Debug, Default)]
pub struct PickerItem {
    /// Emitted on confirm or toggle.
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconName>,
    /// Muted text after the label; searched with it.
    pub secondary: Option<SharedString>,
    /// The bytes of the label and of the secondary text that a search
    /// matched, sorted and apart.
    pub matched: (Vec<Range<usize>>, Vec<Range<usize>>),
    /// The secondary text gives way before the label does.
    pub whole_label: bool,
    /// A muted second line (not searched).
    pub description: Option<SharedString>,
    /// Muted text that runs on after the label and wraps, clamped to two
    /// lines (profile and permission descriptions; not searched).
    pub detail: Option<SharedString>,
    /// Small icons at the end of the row (model capabilities). `None` keeps
    /// the slot empty so the icons line up across rows.
    pub badges: Vec<Option<(IconName, TextColor)>>,
    /// Right-aligned muted text, e.g. "Needs review" or a key hint.
    pub trailing: Option<SharedString>,
    pub checked: bool,
    pub disabled: bool,
    /// Why the row is disabled; shown as its second line.
    pub disabled_reason: Option<SharedString>,
    /// A letter tile instead of the icon (projects); two lines tall when the
    /// row has a description.
    pub monogram: Option<SharedString>,
    /// A caller-built tile (project icon) instead of the monogram tile.
    pub tile: Option<PickerTile>,
    /// A status glyph after the label.
    pub glyph: Option<PickerGlyph>,
    /// Extra searched text (not shown), e.g. a path.
    pub keywords: Vec<SharedString>,
    /// Shown while the mouse rests on the row; the first line is its title.
    pub tooltip: Option<SharedString>,
    /// The description's colour (default muted).
    pub description_color: Option<TextColor>,
    /// Render the description in the monospace face (paths).
    pub description_mono: bool,
    /// A spinner in place of the icon: work on this row is in progress.
    pub busy: bool,
    /// A small chip after the label (e.g. "base").
    pub tag: Option<(SharedString, Tone)>,
    /// Multi mode only.
    pub mark: PickerMark,
}

/// A small status glyph in a picker row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PickerGlyph {
    Icon(IconName, TextColor),
    Dot(Tone),
    /// A dot fading in and out: work in progress.
    PulseDot(Tone),
}

impl PickerGlyph {
    fn render(self) -> AnyElement {
        match self {
            PickerGlyph::Icon(icon, color) => Icon::new(icon)
                .size(IconSize::XSmall)
                .color(color)
                .into_any_element(),
            PickerGlyph::Dot(tone) => StatusDot::new(tone).into_any_element(),
            PickerGlyph::PulseDot(tone) => StatusDot::new(tone)
                .size(rems(0.5))
                .pulse(true)
                .into_any_element(),
        }
    }
}

impl PickerItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Default::default()
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn secondary(mut self, text: impl Into<SharedString>) -> Self {
        self.secondary = Some(text.into());
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Marks what a search matched in the label and the secondary text, for
    /// a picker with [`Picker::prefiltered`] rows. The byte ranges are sorted
    /// and do not overlap.
    pub fn matched(mut self, label: Vec<Range<usize>>, secondary: Vec<Range<usize>>) -> Self {
        self.matched = (label, secondary);
        self
    }

    /// Truncates the secondary text before the label (files and folders).
    pub fn whole_label(mut self) -> Self {
        self.whole_label = true;
        self
    }

    /// Muted text after the label, wrapping to at most two lines.
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// End-of-row icons; `None` is an empty slot.
    pub fn badges(mut self, badges: Vec<Option<(IconName, TextColor)>>) -> Self {
        self.badges = badges;
        self
    }

    pub fn trailing(mut self, text: impl Into<SharedString>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Disables the row when `reason` is `Some`; the reason replaces its
    /// description. `None` leaves the row enabled.
    pub fn disabled(mut self, reason: Option<impl Into<SharedString>>) -> Self {
        if let Some(reason) = reason {
            self.disabled = true;
            self.disabled_reason = Some(reason.into());
        }
        self
    }

    /// A letter tile in place of the icon.
    pub fn monogram(mut self, text: impl Into<SharedString>) -> Self {
        self.monogram = Some(text.into());
        self
    }

    /// A caller-built tile in place of the monogram tile; it receives the
    /// size the row wants.
    pub fn tile(mut self, build: impl Fn(gpui::Rems, &mut App) -> AnyElement + 'static) -> Self {
        self.tile = Some(PickerTile(Rc::new(build)));
        self
    }

    pub fn glyph(mut self, glyph: PickerGlyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Searched but not shown.
    pub fn keyword(mut self, keyword: impl Into<SharedString>) -> Self {
        self.keywords.push(keyword.into());
        self
    }

    /// Text for the mouse only, so nothing the row needs to be understood.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn description_color(mut self, color: impl Into<TextColor>) -> Self {
        self.description_color = Some(color.into());
        self
    }

    pub fn description_mono(mut self) -> Self {
        self.description_mono = true;
        self
    }

    /// A spinner in place of the icon.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// A [`Badge`] chip after the label.
    pub fn tag(mut self, label: impl Into<SharedString>, tone: Tone) -> Self {
        self.tag = Some((label.into(), tone));
        self
    }

    /// In a multi-mode picker: one choice of its section. The owner clears
    /// the others when it is toggled.
    pub fn radio(mut self) -> Self {
        self.mark = PickerMark::Radio;
        self
    }

    /// In a multi-mode picker: a row that does something. It emits
    /// `Confirm` and has no checked state.
    pub fn action(mut self) -> Self {
        self.mark = PickerMark::Action;
        self
    }

    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.label.to_lowercase().contains(query)
            || self
                .secondary
                .iter()
                .chain(&self.keywords)
                .any(|s| s.to_lowercase().contains(query))
    }
}

/// A group of rows under an optional [`GroupLabel`] header.
#[derive(Clone, Debug, Default)]
pub struct PickerSection {
    pub title: Option<SharedString>,
    pub icon: Option<IconName>,
    pub items: Vec<PickerItem>,
    /// A search for one of these shows the whole section ([`names_group`]).
    pub group_names: &'static [&'static str],
}

impl PickerSection {
    pub fn new(title: Option<impl Into<SharedString>>, items: Vec<PickerItem>) -> Self {
        Self {
            title: title.map(Into::into),
            icon: None,
            items,
            group_names: &[],
        }
    }

    /// Lower-case names a search finds the whole section by.
    pub fn group_names(mut self, names: &'static [&'static str]) -> Self {
        self.group_names = names;
        self
    }

    /// An icon before the section title.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The optional switch row above the list (e.g. "Delegation").
#[derive(Clone, Debug)]
pub struct PickerSwitch {
    pub label: SharedString,
    pub description: Option<SharedString>,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PickerMode {
    /// Confirming a row emits `Confirm`, then `Dismiss` unless the picker
    /// was built with [`Picker::dismiss_on_confirm`] off.
    #[default]
    Single,
    /// Confirming a row toggles it (`Toggle`); the picker stays open.
    Multi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerEvent {
    /// Single mode: a row was chosen. Multi mode: an action row was.
    Confirm(SharedString),
    /// Multi mode: a row was toggled to `checked`.
    Toggle { id: SharedString, checked: bool },
    /// The switch row was toggled to the given state.
    SwitchToggled(bool),
    /// Escape, or a row was chosen in a single-mode picker that closes on
    /// confirm: close the popover.
    Dismiss,
    /// The back button of a picker opened from another panel ([`Picker::set_back`]).
    Back,
    /// The search text changed (the owner may add rows for it, e.g. "Open <path>").
    QueryChanged(String),
}

/// A row of the filtered list, in render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Switch,
    Header(usize),
    Item { section: usize, item: usize },
}

/// Whether `query` is the start of a name, or of a later word of one: "brow"
/// names "agent browser". A match inside a word would show whole groups for
/// almost any letter.
pub fn names_group(names: &[&str], query: &str) -> bool {
    let query = query.trim().to_lowercase();
    !query.is_empty()
        && names.iter().any(|name| {
            name.match_indices(query.as_str())
                .any(|(at, _)| at == 0 || name[..at].ends_with(' '))
        })
}

/// The visible entries for `query` (lower-cased): the switch row (only while
/// not searching), then each section with matches under its header. The query
/// is `""` for rows that are already filtered.
fn filter_entries(sections: &[PickerSection], has_switch: bool, query: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    if has_switch && query.is_empty() {
        entries.push(Entry::Switch);
    }
    for (s, section) in sections.iter().enumerate() {
        let mut header = section.title.is_some();
        let whole = names_group(section.group_names, query);
        for (i, item) in section.items.iter().enumerate() {
            if whole || item.matches(query) {
                if header {
                    entries.push(Entry::Header(s));
                    header = false;
                }
                entries.push(Entry::Item {
                    section: s,
                    item: i,
                });
            }
        }
    }
    entries
}

/// The next selectable index after (or before) `from`, wrapping around.
fn step(selectable: &[bool], from: Option<usize>, forward: bool) -> Option<usize> {
    let len = selectable.len();
    if len == 0 {
        return None;
    }
    let start = match (from, forward) {
        (Some(ix), true) => ix + 1,
        (Some(ix), false) => ix + len - 1,
        (None, true) => 0,
        (None, false) => len - 1,
    };
    (0..len)
        .map(|k| {
            if forward {
                (start + k) % len
            } else {
                (start + len - k) % len
            }
        })
        .find(|&ix| selectable[ix])
}

/// The entry to scroll to so the highlighted row is visible: the first row
/// of a group brings its header along.
fn scroll_target(entries: &[Entry], ix: usize) -> usize {
    match ix.checked_sub(1).and_then(|prev| entries.get(prev)) {
        Some(Entry::Header(_)) => ix - 1,
        _ => ix,
    }
}

/// One line of text with the matched parts set off.
fn matched_text(
    text: &SharedString,
    matched: &[Range<usize>],
    color: TextColor,
    cx: &App,
) -> AnyElement {
    if matched.is_empty() {
        return Label::new(text.clone())
            .color(color)
            .truncate()
            .into_any_element();
    }
    let style = HighlightStyle {
        color: Some(cx.theme().colors.text.accent),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    div()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Ui)
        .text_color(color.hsla(cx))
        .child(
            StyledText::new(text.clone())
                .with_highlights(matched.iter().map(|range| (range.clone(), style))),
        )
        .into_any_element()
}

/// The virtualized list's height in rems: every entry is one row, capped.
fn virtual_list_height(entries: usize, row: f32, max: f32) -> f32 {
    (entries as f32 * row).min(max)
}

/// A searchable list of grouped rows for a popover. Up/Down move the
/// highlight past disabled rows, Enter confirms, Escape dismisses, typing
/// filters (case-insensitive, label and secondary text). Mouse hover moves
/// the highlight.
///
/// ```ignore
/// let picker = cx.new(|cx| {
///     Picker::new("model-picker", PickerMode::Single, window, cx)
///         .title("Model")
///         .searchable("Search models", window, cx)
///         .footer(|_, _| SegmentedControl::new("thinking", "Thinking").into_any_element())
/// });
/// picker.update(cx, |p, cx| p.set_sections(sections, cx));
/// cx.subscribe(&picker, |this, _, event: &PickerEvent, cx| match event {
///     PickerEvent::Confirm(id) => this.select_model(id, cx),
///     PickerEvent::Dismiss => this.close_popover(cx),
///     _ => {}
/// });
/// ```
pub struct Picker {
    id: SharedString,
    mode: PickerMode,
    /// Single mode: a [`Radio`] mark leads each row.
    radio: bool,
    dismiss_on_confirm: bool,
    focus_handle: FocusHandle,
    search: Option<Entity<TextArea>>,
    query: String,
    title: Option<SharedString>,
    back: bool,
    header_actions: Option<RenderSlot>,
    footer: Option<RenderSlot>,
    show_count: bool,
    empty_text: SharedString,
    width: Rems,
    /// Cap on the list; `None` fits the panel into [`PANEL_MAX_HEIGHT`].
    max_list_height: Option<Rems>,
    sections: Vec<PickerSection>,
    switch: Option<PickerSwitch>,
    entries: Vec<Entry>,
    highlighted: Option<usize>,
    /// The highlight was moved with the keyboard (outlined), not the mouse.
    keyboard_highlight: bool,
    scroll: ScrollHandle,
    /// The owner filters the rows (see [`Picker::prefiltered`]).
    prefiltered: bool,
    /// Opt-in: render the rows in a `uniform_list` (see [`Picker::virtualized`]).
    virtualized: bool,
    uniform: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Picker {
    pub fn new(
        id: impl Into<SharedString>,
        mode: PickerMode,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            mode,
            radio: false,
            dismiss_on_confirm: true,
            focus_handle: cx.focus_handle(),
            search: None,
            query: String::new(),
            title: None,
            back: false,
            header_actions: None,
            footer: None,
            show_count: false,
            empty_text: "No matches".into(),
            width: rems(20.),
            max_list_height: None,
            sections: Vec::new(),
            switch: None,
            entries: Vec::new(),
            highlighted: None,
            keyboard_highlight: false,
            scroll: ScrollHandle::new(),
            prefiltered: false,
            virtualized: false,
            uniform: UniformListScrollHandle::new(),
            _subscriptions: Vec::new(),
        }
    }

    /// Whether choosing a row in single mode emits [`PickerEvent::Dismiss`]
    /// after [`PickerEvent::Confirm`] (default `true`). Turn it off when the
    /// picker has controls that apply to the choice, like a model's reasoning
    /// level.
    pub fn dismiss_on_confirm(mut self, dismiss: bool) -> Self {
        self.dismiss_on_confirm = dismiss;
        self
    }

    /// Single mode: lead each row with a [`Radio`] mark, for choices where
    /// the options are peers (a profile, a rule set) rather than things with
    /// their own icon. Multi mode always leads with a [`Checkbox`].
    pub fn radio(mut self) -> Self {
        self.radio = true;
        self
    }

    /// A title row above the list.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Elements on the right of the title row (e.g. refresh or settings
    /// [`IconButton`](crate::components::IconButton)s). Needs a title.
    pub fn header_actions(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.header_actions = Some(Rc::new(render));
        self
    }

    /// Arbitrary elements under the list (e.g. a [`SegmentedControl`](crate::components::SegmentedControl)).
    pub fn footer(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.footer = Some(Rc::new(render));
        self
    }

    /// The number of rows, muted on the right of the title row.
    pub fn show_count(mut self, show: bool) -> Self {
        self.show_count = show;
        self
    }

    /// Shown when nothing matches (default "No matches").
    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty_text = text.into();
        self
    }

    /// The panel width (default 20rem).
    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    /// The list's maximum height before it scrolls (default 22rem).
    pub fn max_list_height(mut self, height: Rems) -> Self {
        self.max_list_height = Some(height);
        self
    }

    /// Shows the rows as given, whatever the search text: the owner searches
    /// on [`PickerEvent::QueryChanged`] and sets the rows it found.
    pub fn prefiltered(mut self) -> Self {
        self.prefiltered = true;
        self
    }

    /// Renders only the visible rows, for long lists (branches, files).
    /// Every row (item, group header, switch) gets one fixed height, so
    /// items must be single-line: no description, detail or two-line tile.
    pub fn virtualized(mut self, virtualized: bool) -> Self {
        self.virtualized = virtualized;
        self
    }

    /// Adds a single-line search field that filters the rows and owns the
    /// keyboard focus.
    pub fn searchable(
        mut self,
        placeholder: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = placeholder.into();
        let search = cx.new(|cx| {
            let mut field = TextArea::new(cx).placeholder(placeholder).single_line(true);
            field.set_intercept_navigation(true);
            field
        });
        self._subscriptions
            .push(cx.subscribe_in(&search, window, Self::on_search_event));
        self.search = Some(search);
        self
    }

    pub fn set_sections(&mut self, sections: Vec<PickerSection>, cx: &mut Context<Self>) {
        self.sections = sections;
        self.refilter(false);
        cx.notify();
    }

    /// Shows a back button before the title, for a picker opened from
    /// another panel; it emits [`PickerEvent::Back`]. Needs a title.
    pub fn set_back(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.back != back {
            self.back = back;
            cx.notify();
        }
    }

    /// The text shown when nothing matches.
    pub fn set_empty_text(&mut self, text: impl Into<SharedString>) {
        self.empty_text = text.into();
    }

    pub fn set_switch(&mut self, switch: Option<PickerSwitch>, cx: &mut Context<Self>) {
        self.switch = switch;
        self.refilter(false);
        cx.notify();
    }

    /// Clears the search and highlights the checked row; call when opening.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.keyboard_highlight = false;
        if let Some(search) = &self.search {
            search.update(cx, |field, cx| field.load_document("", cx));
        }
        self.refilter(true);
        cx.notify();
    }

    /// Highlights the first row for the current search, for a caller that
    /// changed the rows to suit it.
    pub fn highlight_first(&mut self, cx: &mut Context<Self>) {
        self.refilter(true);
        cx.notify();
    }

    /// Focuses the search field, or the list when there is none.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle(cx), cx);
    }

    /// The id of the highlighted row.
    pub fn highlighted_id(&self) -> Option<&SharedString> {
        match self.highlighted.and_then(|ix| self.entries.get(ix)) {
            Some(Entry::Item { section, item }) => Some(&self.sections[*section].items[*item].id),
            _ => None,
        }
    }

    fn item(&self, section: usize, item: usize) -> &PickerItem {
        &self.sections[section].items[item]
    }

    fn selectable(&self) -> Vec<bool> {
        self.entries
            .iter()
            .map(|entry| match entry {
                Entry::Switch => true,
                Entry::Header(_) => false,
                Entry::Item { section, item } => !self.item(*section, *item).disabled,
            })
            .collect()
    }

    /// Rebuilds the visible rows. Keeps the highlighted row when it is still
    /// visible unless `reset`; otherwise highlights the checked row (no query)
    /// or the first match.
    fn refilter(&mut self, reset: bool) {
        let previous = (!reset)
            .then(|| {
                self.highlighted
                    .and_then(|ix| self.entries.get(ix).copied())
            })
            .flatten();
        let query = if self.prefiltered {
            String::new()
        } else {
            self.query.trim().to_lowercase()
        };
        self.entries = filter_entries(&self.sections, self.switch.is_some(), &query);
        let selectable = self.selectable();
        let is_item = |ix: &usize| matches!(self.entries[*ix], Entry::Item { .. });
        let kept = previous.and_then(|p| self.entries.iter().position(|e| *e == p));
        let checked = query.is_empty().then(|| {
            self.entries.iter().position(|entry| match entry {
                Entry::Item { section, item } => {
                    let item = self.item(*section, *item);
                    item.checked && !item.disabled
                }
                _ => false,
            })
        });
        self.highlighted = kept
            .filter(|ix| selectable[*ix])
            .or(checked.flatten())
            .or_else(|| (0..selectable.len()).find(|ix| selectable[*ix] && is_item(ix)))
            .or_else(|| step(&selectable, None, true));
        // Search results are chosen with the keyboard: show what Enter opens.
        if reset && self.prefiltered {
            self.keyboard_highlight = true;
        }
        // A refresh that keeps the highlighted row (a toggle's state coming
        // back) leaves the scroll where the user has it.
        if let Some(ix) = self.highlighted
            && kept != Some(ix)
        {
            self.scroll_to(ix);
        }
    }

    /// Scrolls entry `ix` into view.
    fn scroll_to(&self, ix: usize) {
        if self.virtualized {
            self.uniform
                .scroll_to_item(scroll_target(&self.entries, ix), ScrollStrategy::Nearest);
        } else {
            self.scroll.scroll_to_item(ix);
        }
    }

    fn move_highlight(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(ix) = step(&self.selectable(), self.highlighted, forward) {
            self.highlighted = Some(ix);
            self.keyboard_highlight = true;
            self.scroll_to(ix);
            cx.notify();
        }
    }

    fn confirm(&mut self, ix: usize, cx: &mut Context<Self>) {
        match self.entries.get(ix).copied() {
            Some(Entry::Switch) => {
                if let Some(switch) = &mut self.switch {
                    switch.on = !switch.on;
                    let on = switch.on;
                    cx.emit(PickerEvent::SwitchToggled(on));
                }
            }
            Some(Entry::Item { section, item }) => {
                let row = &mut self.sections[section].items[item];
                if row.disabled {
                    return;
                }
                match self.mode {
                    PickerMode::Single => {
                        cx.emit(PickerEvent::Confirm(row.id.clone()));
                        if self.dismiss_on_confirm {
                            cx.emit(PickerEvent::Dismiss);
                        }
                    }
                    PickerMode::Multi if row.mark == PickerMark::Action => {
                        cx.emit(PickerEvent::Confirm(row.id.clone()));
                    }
                    PickerMode::Multi => {
                        row.checked = row.mark == PickerMark::Radio || !row.checked;
                        cx.emit(PickerEvent::Toggle {
                            id: row.id.clone(),
                            checked: row.checked,
                        });
                    }
                }
            }
            _ => return,
        }
        self.highlighted = Some(ix);
        cx.notify();
    }

    fn on_nav(&mut self, key: NavKey, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            NavKey::Up => self.move_highlight(false, cx),
            NavKey::Down => self.move_highlight(true, cx),
            NavKey::Enter => {
                if let Some(ix) = self.highlighted {
                    self.confirm(ix, cx);
                }
            }
            NavKey::Tab => window.focus_next(cx),
            NavKey::Escape => cx.emit(PickerEvent::Dismiss),
        }
    }

    fn on_search_event(
        &mut self,
        search: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Changed => {
                let text = search.read(cx).text().to_string();
                if text != self.query {
                    self.query = text.clone();
                    self.refilter(true);
                    cx.emit(PickerEvent::QueryChanged(text));
                    cx.notify();
                }
            }
            TextAreaEvent::Navigate(key) => self.on_nav(*key, window, cx),
            TextAreaEvent::Submit => self.on_nav(NavKey::Enter, window, cx),
            _ => {}
        }
    }

    /// Keys while the list itself is focused (no search field).
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let key = match event.keystroke.key.as_str() {
            "up" => NavKey::Up,
            "down" => NavKey::Down,
            "enter" | "space" => NavKey::Enter,
            "escape" => NavKey::Escape,
            _ => return,
        };
        cx.stop_propagation();
        self.on_nav(key, window, cx);
    }

    fn render_switch(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(switch) = &self.switch else {
            return div().into_any_element();
        };
        let highlighted = self.highlighted == Some(ix);
        let hover = cx.theme().colors.ghost.hover;
        let mut row = Switch::new(
            SharedString::from(format!("{}-switch", self.id)),
            switch.label.clone(),
            switch.on,
        )
        .full_width()
        .on_toggle({
            let picker = cx.entity().downgrade();
            move |_, _, cx| {
                let _ = picker.update(cx, |picker, cx| picker.confirm(ix, cx));
            }
        });
        if let Some(description) = &switch.description {
            row = row.description(description.clone());
        }
        div()
            .id(SharedString::from(format!("{}-switch-row", self.id)))
            .rounded(crate::style::radius::MD)
            .when(highlighted, |el| el.bg(hover))
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover(ix, cx)))
            .child(row)
            .into_any_element()
    }

    /// One list row. Virtualized rows are wrapped to a fixed height.
    fn render_entry(&self, ix: usize, entry: Entry, cx: &mut Context<Self>) -> AnyElement {
        let row = match entry {
            Entry::Switch => self.render_switch(ix, cx),
            Entry::Header(section) => {
                let section = &self.sections[section];
                let mut label = GroupLabel::new(section.title.clone().unwrap_or_default()).dense();
                if let Some(icon) = section.icon {
                    label = label.icon(icon);
                }
                let first = ix == 0;
                div()
                    .when(!first && !self.virtualized, |el| el.pt_2())
                    .when(self.virtualized, |el| el.h_full().flex().items_end())
                    .child(label)
                    .into_any_element()
            }
            Entry::Item { section, item } => {
                let row = self.render_item(ix, section, item, cx);
                // A rule sets the actions apart from the choices above them.
                let starts_actions = self.is_action(entry)
                    && ix
                        .checked_sub(1)
                        .is_some_and(|prev| !self.is_action(self.entries[prev]));
                if starts_actions {
                    div()
                        .child(div().py_1().child(Divider::horizontal()))
                        .child(row)
                        .into_any_element()
                } else {
                    row
                }
            }
        };
        if self.virtualized {
            div()
                .h(rems(virtual_row_height() + 1. / 16.))
                .pb(px(1.))
                .overflow_hidden()
                .child(row)
                .into_any_element()
        } else {
            row
        }
    }

    fn hover(&mut self, ix: usize, cx: &mut Context<Self>) {
        if (self.highlighted != Some(ix) || self.keyboard_highlight)
            && self.selectable().get(ix) == Some(&true)
        {
            self.highlighted = Some(ix);
            self.keyboard_highlight = false;
            cx.notify();
        }
    }

    /// Whether `entry` is an action row of a multi-mode picker.
    fn is_action(&self, entry: Entry) -> bool {
        self.mode == PickerMode::Multi
            && matches!(entry, Entry::Item { section, item }
                if self.item(section, item).mark == PickerMark::Action)
    }

    fn render_item(
        &self,
        ix: usize,
        section: usize,
        item: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fixed = self.virtualized;
        let row = self.item(section, item);
        let highlighted = self.highlighted == Some(ix);
        let second_line = if row.disabled {
            row.disabled_reason.clone().or(row.description.clone())
        } else {
            row.description.clone()
        };
        let name = match (&row.secondary, &row.detail) {
            (Some(secondary), _) => SharedString::from(format!("{}, {secondary}", row.label)),
            (None, Some(detail)) => SharedString::from(format!("{}, {detail}", row.label)),
            (None, None) => row.label.clone(),
        };
        let multi = self.mode == PickerMode::Multi;
        let role = match (multi, row.mark) {
            (true, PickerMark::Check) => Role::MenuItemCheckBox,
            (true, PickerMark::Action) => Role::MenuItem,
            _ => Role::MenuItemRadio,
        };
        let action = self.is_action(Entry::Item { section, item });
        let label_color = if row.disabled {
            TextColor::Disabled
        } else {
            TextColor::Default
        };
        let muted = if row.disabled {
            TextColor::Disabled
        } else {
            TextColor::Muted
        };
        let colors = cx.theme().colors.clone();
        let two_lines = second_line.is_some();
        let description_color = row.description_color.filter(|_| !row.disabled);
        let description_mono = row.description_mono && !row.disabled;
        // The mouse highlight is the button's own hover; a keyboard one is
        // outlined.
        let outline = highlighted && self.keyboard_highlight;

        let leading = if action {
            None
        } else if multi && row.mark == PickerMark::Check {
            Some(
                Checkbox::new(row.checked)
                    .disabled(row.disabled)
                    .into_any_element(),
            )
        } else if multi || self.radio {
            Some(
                Radio::new(row.checked)
                    .disabled(row.disabled)
                    .into_any_element(),
            )
        } else {
            None
        };

        let title = match &row.detail {
            // Label and detail flow as one paragraph, clamped to two lines.
            Some(detail) => {
                let label_len = row.label.len();
                let text = SharedString::from(format!("{}  {detail}", row.label));
                let detail_color = muted.hsla(cx);
                let label_hsla = label_color.hsla(cx);
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(detail_color)
                    .child(StyledText::new(text).with_highlights([(
                        0..label_len,
                        HighlightStyle {
                            color: Some(label_hsla),
                            font_weight: Some(FontWeight::MEDIUM),
                            ..Default::default()
                        },
                    )]))
                    .into_any_element()
            }
            None => div()
                .h_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .child(div().min_w_0().child(matched_text(
                    &row.label,
                    &row.matched.0,
                    label_color,
                    cx,
                )))
                .when_some(row.glyph, |el, glyph| el.child(glyph.render()))
                .when_some(row.secondary.clone(), |el, secondary| {
                    el.child(
                        div()
                            .min_w_0()
                            // Takes only what the label leaves.
                            .when(row.whole_label, |el| el.flex_1())
                            .child(matched_text(&secondary, &row.matched.1, muted, cx)),
                    )
                })
                .when_some(row.tag.clone(), |el, (label, tone)| {
                    el.child(Badge::new(label).tone(tone))
                })
                .into_any_element(),
        };

        let content = div()
            .h_flex()
            .when(row.detail.is_some(), |el| el.items_start())
            .flex_1()
            .min_w_0()
            .gap_2()
            .children(leading)
            .when_some(row.monogram.clone(), |el, text| {
                let size = if two_lines { rems(1.75) } else { rems(1.) };
                if let Some(tile) = &row.tile {
                    return el.child((tile.0)(size, cx));
                }
                el.child(
                    div()
                        .flex_none()
                        .size(size)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(crate::style::radius::MD)
                        .border_1()
                        .border_color(colors.border.variant)
                        .bg(colors.element.background)
                        .text_color(colors.text.muted)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_role(if two_lines {
                            TextRole::Ui
                        } else {
                            TextRole::Caption
                        })
                        .child(text),
                )
            })
            .when(row.monogram.is_none(), |el| {
                el.when(row.icon.is_some() || row.busy, |el| {
                    // Centred on the first line of text.
                    el.child(
                        div()
                            .flex_none()
                            .h(TextRole::Ui.line_height())
                            .flex()
                            .items_center()
                            .child(match (row.busy, row.icon) {
                                (false, Some(icon)) => Icon::new(icon)
                                    .size(IconSize::Medium)
                                    .color(muted)
                                    .into_any_element(),
                                _ => Spinner::new()
                                    .size(IconSize::Medium)
                                    .color(muted)
                                    .into_any_element(),
                            }),
                    )
                })
            })
            .child(div().v_flex().flex_1().min_w_0().child(title).when_some(
                second_line,
                |el, text| {
                    el.child(
                        Label::new(text)
                            .role(TextRole::Caption)
                            .color(description_color.unwrap_or(muted))
                            .when(description_mono, |l| l.mono())
                            .truncate(),
                    )
                },
            ))
            .when_some(row.trailing.clone(), |el, trailing| {
                el.child(div().flex_none().child(Label::new(trailing).color(muted)))
            })
            .when(!row.badges.is_empty(), |el| {
                el.child(
                    div()
                        .h_flex()
                        .flex_none()
                        .gap_2()
                        .children(row.badges.iter().map(|badge| {
                            match badge {
                                Some((icon, color)) => Icon::new(*icon)
                                    .size(IconSize::Medium)
                                    .color(if row.disabled {
                                        TextColor::Disabled
                                    } else {
                                        *color
                                    })
                                    .into_any_element(),
                                None => div().size(IconSize::Medium.rems()).into_any_element(),
                            }
                        })),
                )
            });

        // One-line rows are compact; rows with a second line or a wrapping
        // detail grow. Virtualized rows keep their fixed slot height.
        let grows = two_lines || row.detail.is_some();
        let base = ButtonLike::new(
            SharedString::from(format!("{}-item-{}", self.id, row.id)),
            name,
        )
        .role(role)
        .size(if fixed || grows {
            ControlSize::Large
        } else {
            ControlSize::Medium
        })
        .when(!fixed && grows, |b| b.auto_height())
        .full_width()
        // Checked rows carry the selection tint, as in the web app.
        .selected(row.checked && !row.disabled)
        .highlighted(outline)
        .when(!action, |b| b.toggled(row.checked))
        .disabled(row.disabled)
        .when_some(row.tooltip.clone(), |b, text| b.tooltip(text, None))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.confirm(ix, cx)))
        .child(content);
        div()
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover(ix, cx)))
            .child(base)
            .into_any_element()
    }
}

impl Focusable for Picker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.search {
            Some(search) => search.focus_handle(cx),
            None => self.focus_handle.clone(),
        }
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let colors = cx.theme().colors.clone();
        let item_count = self
            .entries
            .iter()
            .filter(|entry| matches!(entry, Entry::Item { .. }))
            .count();
        let entries = self.entries.clone();
        let virtualized = self.virtualized;
        // Rows of a section sit 1px apart; sections are 8px apart.
        let rows: Vec<AnyElement> = if virtualized {
            Vec::new()
        } else {
            entries
                .iter()
                .enumerate()
                .map(|(ix, entry)| self.render_entry(ix, *entry, cx))
                .collect()
        };
        let header_actions = self.header_actions.clone().map(|render| render(window, cx));
        let footer = self.footer.clone().map(|render| render(window, cx));
        let back = self.back.then(|| {
            IconButton::new(
                SharedString::from(format!("{}-back", self.id)),
                IconName::ArrowLeft,
                "Back",
            )
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Back)))
            .into_any_element()
        });
        let has_header = self.title.is_some();
        let list_max = self.max_list_height.unwrap_or_else(|| {
            let chrome = if has_header { HEADER_HEIGHT } else { 0. }
                + if self.search.is_some() {
                    SEARCH_HEIGHT + if has_header { 0. } else { 0.5 }
                } else {
                    0.
                }
                + if footer.is_some() { FOOTER_HEIGHT } else { 0. };
            rems(PANEL_MAX_HEIGHT - chrome)
        });

        div()
            .id(self.id.clone())
            .role(Role::Menu)
            .aria_label(self.title.clone().unwrap_or_else(|| self.id.clone()))
            .when(self.search.is_none(), |el| {
                el.track_focus(&self.focus_handle)
            })
            .on_key_down(cx.listener(Self::on_key_down))
            .v_flex()
            .w(crate::phone::panel_width(self.width))
            .text_role(TextRole::Ui)
            .when_some(self.title.clone(), |el, title| {
                el.child(
                    PanelHeader::new(title)
                        .popover()
                        .leading(back)
                        .when(self.show_count, |h| h.count(item_count.to_string()))
                        .actions(header_actions),
                )
            })
            .when_some(self.search.clone(), |el, search| {
                el.child(
                    div()
                        .px_2()
                        .pb_2()
                        .when(!has_header, |el| el.pt_2())
                        .child(SearchField::new(&search)),
                )
            })
            .child(if virtualized {
                let height = virtual_list_height(
                    entries.len(),
                    virtual_row_height() + 1. / 16.,
                    list_max.0 - 0.5,
                );
                let list = uniform_list(
                    SharedString::from(format!("{}-list", self.id)),
                    entries.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        range
                            .map(|ix| {
                                let entry = this.entries[ix];
                                this.render_entry(ix, entry, cx)
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.uniform)
                .w_full()
                .h(rems(height));
                div()
                    .relative()
                    .px_2()
                    .pb_2()
                    .when(!has_header && self.search.is_none(), |el| el.pt_2())
                    .child(list)
                    .when(item_count == 0, |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .py_1p5()
                                .child(Label::new(self.empty_text.clone()).color(TextColor::Muted)),
                        )
                    })
                    .child(Scrollbar::new(
                        SharedString::from(format!("{}-scrollbar", self.id)),
                        self.uniform.clone(),
                    ))
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .child(
                        div()
                            .id(SharedString::from(format!("{}-list", self.id)))
                            .v_flex()
                            .gap(gpui::px(1.))
                            .max_h(list_max)
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px_2()
                            .pb_2()
                            .when(!has_header && self.search.is_none(), |el| el.pt_2())
                            .children(rows)
                            .when(item_count == 0, |el| {
                                el.child(div().px_1p5().py_1p5().child(
                                    Label::new(self.empty_text.clone()).color(TextColor::Muted),
                                ))
                            }),
                    )
                    .child(Scrollbar::new(
                        SharedString::from(format!("{}-scrollbar", self.id)),
                        self.scroll.clone(),
                    ))
                    .into_any_element()
            })
            .when_some(footer, |el, footer| {
                el.child(
                    div()
                        .border_t_1()
                        .border_color(colors.border.default)
                        .p_1p5()
                        .child(footer),
                )
            })
    }
}

/// A ghost toolbar button that opens a picker: icon, optional label, muted
/// suffix (e.g. "(M)"), optional chevron and an accent dot badge. Icon-only
/// when there is no label; `name` is always the accessible name.
///
/// ```ignore
/// PickerTrigger::new("model", "Model: Claude Opus 5.5")
///     .icon(IconName::Sparkles)
///     .label("Claude Opus 5.5")
///     .suffix("(M)")
///     .open(self.model_open)
///     .on_click(cx.listener(|this, _, window, cx| this.toggle_model(window, cx)))
/// ```
#[derive(IntoElement)]
pub struct PickerTrigger {
    base: ButtonLike,
    icon: Option<IconName>,
    label: Option<SharedString>,
    suffix: Option<SharedString>,
    chevron: bool,
    dot: bool,
}

impl PickerTrigger {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            base: ButtonLike::new(id, name)
                .size(ControlSize::Large)
                .muted()
                .expanded(false),
            icon: None,
            label: None,
            suffix: None,
            chevron: false,
            dot: false,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Muted text after the label.
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// A trailing chevron.
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    /// A small accent dot on the icon (e.g. something is active).
    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    /// Whether its popover is open (`aria-expanded`, tinted).
    pub fn open(mut self, open: bool) -> Self {
        self.base = self.base.expanded(open).selected(open);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.base = self.base.disabled(disabled);
        self
    }

    /// Truncates the label when space is short.
    pub fn shrink(mut self) -> Self {
        self.base = self.base.shrink();
        self
    }

    /// A tooltip with the key that changes the value without opening it.
    pub fn tooltip(
        mut self,
        text: impl Into<SharedString>,
        shortcut: Option<SharedString>,
    ) -> Self {
        self.base = self.base.tooltip(text, shortcut);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.base = self.base.on_click(handler);
        self
    }
}

impl RenderOnce for PickerTrigger {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let mut base = self.base;
        if self.label.is_none() && !self.chevron {
            base = base.square();
        }
        // The icon follows the button's text: muted until hovered or open.
        let (rest, hover) = if base.is_disabled() {
            (c.text.disabled, c.text.disabled)
        } else if base.is_selected() {
            (c.text.default, c.text.default)
        } else {
            (c.text.muted, c.text.default)
        };
        base.when_some(self.icon, |el, icon| {
            el.child(
                div()
                    .relative()
                    .flex_none()
                    .child(
                        svg()
                            .path(icon.path())
                            .flex_none()
                            .size(IconSize::Large.rems())
                            .text_color(rest)
                            .group_hover(BUTTON_GROUP, move |st| st.text_color(hover)),
                    )
                    .when(self.dot, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(rems(-0.25))
                                .right(rems(-0.375))
                                .child(StatusDot::new(Tone::Brand)),
                        )
                    }),
            )
        })
        .when_some(self.label, |el, label| {
            el.child(div().min_w_0().truncate().child(label))
        })
        .when_some(self.suffix, |el, suffix| {
            el.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(c.text.muted)
                    .child(suffix),
            )
        })
        .when(self.chevron, |el| {
            el.child(
                Icon::new(IconName::ChevronDown)
                    .size(IconSize::XSmall)
                    .color(TextColor::Muted),
            )
        })
    }
}

#[cfg(test)]
#[path = "tests/picker.rs"]
mod tests;
