//! The tool card shell, as the web's `cards/CardShell`, `CardHeader`,
//! `StatusGlyph`, `CardSheet` and `CardFooter`: a header (status glyph, the
//! tool name and its leading argument in monospace), a recessed sheet of
//! hairline-divided sections, and a footer of chips and actions. The body
//! springs to its height (`AnimatedSize`), so output arriving, a skeleton
//! giving way to the result, or collapsing never jumps.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, InteractiveText,
    IntoElement, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    StyledText, TextRun, Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::motion::{AnimatedSize, Crossfade};
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_MONO, FONT_SANS, radius};

use super::presentation::paths::basename;
use super::skeleton::bar;

/// A named glyph that replaces the tone's circled icon (`CardGlyph`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardGlyph {
    /// Work that outlived the call (a promoted background task), or an
    /// approved call waiting to be dispatched.
    Pending,
    Bell,
    BellRing,
    BellDot,
    Compaction,
    Branch,
    Subagent,
    CheckIn,
    System,
}

impl CardGlyph {
    fn icon(self) -> IconName {
        match self {
            CardGlyph::Pending => IconName::ClockFading,
            CardGlyph::Bell => IconName::Bell,
            CardGlyph::BellRing => IconName::BellRing,
            CardGlyph::BellDot => IconName::BellDot,
            CardGlyph::Compaction => IconName::Layers,
            CardGlyph::Branch => IconName::GitBranch,
            CardGlyph::Subagent => IconName::Users,
            CardGlyph::CheckIn => IconName::ClockAlert,
            CardGlyph::System => IconName::Info,
        }
    }
}

/// What the status glyph shows. Drafting and running spin; waits for the
/// user and settled states are still.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphSpec {
    pub tone: Tone,
    /// Spin even with a named glyph (`dotPulse`).
    pub pulse: bool,
    /// Waiting for the user: a question mark.
    pub waiting: bool,
    pub glyph: Option<CardGlyph>,
}

impl GlyphSpec {
    pub fn new(tone: Tone) -> Self {
        Self {
            tone,
            pulse: false,
            waiting: false,
            glyph: None,
        }
    }

    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }

    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    pub fn glyph(mut self, glyph: Option<CardGlyph>) -> Self {
        self.glyph = glyph;
        self
    }

    /// `StatusGlyph.svelte`: info spins unless a named glyph carries its own
    /// meaning; a wait for the user never spins.
    pub fn spins(&self) -> bool {
        !self.waiting && (self.pulse || (self.glyph.is_none() && self.tone == Tone::Info))
    }

    pub fn icon(&self) -> IconName {
        if let Some(glyph) = self.glyph {
            return glyph.icon();
        }
        if self.waiting {
            return IconName::CircleQuestionMark;
        }
        match self.tone {
            Tone::Success => IconName::CircleCheck,
            Tone::Warning => IconName::CircleAlert,
            Tone::Destructive => IconName::CircleX,
            Tone::Info | Tone::Neutral | Tone::Brand => IconName::Circle,
        }
    }
}

/// The status glyph. A change of state crossfades (the web's compact
/// entrance on its `visualKey`).
#[derive(IntoElement)]
pub struct StatusGlyph {
    id: ElementId,
    spec: GlyphSpec,
}

impl StatusGlyph {
    pub fn new(id: impl Into<ElementId>, spec: GlyphSpec) -> Self {
        Self {
            id: id.into(),
            spec,
        }
    }
}

fn glyph_face(spec: &GlyphSpec) -> AnyElement {
    if spec.spins() {
        Spinner::new()
            .size(IconSize::Medium)
            .color(spec.tone)
            .into_any_element()
    } else {
        Icon::new(spec.icon())
            .size(IconSize::Medium)
            .color(spec.tone)
            .into_any_element()
    }
}

impl RenderOnce for StatusGlyph {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        Crossfade::new(self.id, self.spec, |spec, _, _| glyph_face(spec))
            .flex_none()
            .size(IconSize::Medium.rems())
    }
}

/// Where a link in a card points.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenTarget {
    /// A local file, optionally at a line.
    Path {
        path: String,
        line: Option<u32>,
    },
    Url(String),
}

impl OpenTarget {
    /// Opens the target: URLs in the browser, files in a file tab.
    pub fn open(&self, cx: &mut App) {
        match self {
            OpenTarget::Url(url) => crate::markdown::links::open_web(url, cx),
            OpenTarget::Path { path, line } => crate::files::open::open_path(path, *line, cx),
        }
    }
}

/// The leading argument beside the tool name (`PrimaryArg`).
#[derive(Clone, Debug, PartialEq)]
pub struct PrimaryArg {
    pub text: SharedString,
    pub open: Option<OpenTarget>,
}

/// One fact in the footer (`MetaItem`): duration, `+N`/`−N`, counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub text: SharedString,
    pub tone: Tone,
    pub mono: bool,
    pub open: Option<OpenTarget>,
}

impl Chip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Neutral,
            mono: false,
            open: None,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    pub fn open(mut self, open: Option<OpenTarget>) -> Self {
        self.open = open;
        self
    }
}

type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A footer pill action, such as "View details".
#[derive(Clone)]
pub struct CardAction {
    pub icon: Option<IconName>,
    pub label: SharedString,
    pub aria_label: SharedString,
    pub on_click: ActionHandler,
}

impl CardAction {
    pub fn new(
        label: impl Into<SharedString>,
        aria_label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            icon: None,
            label: label.into(),
            aria_label: aria_label.into(),
            on_click: Rc::new(on_click),
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// Chip height (`h-5` on the web, one step denser here).
const CHIP_HEIGHT: ControlSize = ControlSize::Compact;
/// Hover group of a collapsible header (the expand badge shows on hover).
pub(in crate::views::transcript) const TOGGLE_GROUP: &str = "tool-toggle";
/// Room for the status glyph at the start of the header text: the 14px
/// glyph and its 6px margin, as the thought header's icon gap.
const GLYPH_ROOM: gpui::Rems = rems(1.25);

/// No-break spaces of the sans face that fill [`GLYPH_ROOM`]. The mono
/// face's spaces are 8px each, too coarse a step; the count follows the
/// face's real space width.
fn glyph_indent(cx: &App) -> String {
    let system = cx.text_system();
    let font = gpui::Font {
        family: FONT_SANS.into(),
        ..gpui::Font::default()
    };
    let id = system.resolve_font(&font);
    // Width of one space in ems, then in rems at the header's text size.
    let em = system
        .advance(id, px(1.), '\u{a0}')
        .map_or(0.25, |size| f32::from(size.width));
    let each = em * TextRole::Ui.size().0;
    "\u{a0}".repeat((GLYPH_ROOM.0 / each).round().max(1.) as usize)
}
/// Header line height: the web header is `leading-1.5` of the inherited
/// 1rem body size, so wrapped lines sit 1.5rem apart.
const HEADER_LINE: gpui::Rems = rems(1.5);

/// A footer chip; a chip that opens something is a link.
pub(super) fn render_chip(id: ElementId, chip: Chip, _cx: &App) -> AnyElement {
    let badge = Badge::new(chip.text).tone(chip.tone).mono(chip.mono);
    match chip.open {
        None => badge.into_any_element(),
        Some(target) => badge
            .on_click(id, move |_, _, cx| target.open(cx))
            .into_any_element(),
    }
}

fn render_action(id: ElementId, action: CardAction) -> AnyElement {
    let handler = action.on_click.clone();
    ButtonLike::new(id, action.aria_label)
        .style(ButtonStyle::Filled)
        .size(CHIP_HEIGHT)
        .muted()
        .on_click(move |_: &ClickEvent, window, cx| handler(window, cx))
        .children(action.icon.map(|icon| {
            Icon::new(icon)
                .size(IconSize::Small)
                .color(TextColor::Muted)
        }))
        .child(
            div()
                .text_role(TextRole::Caption)
                .whitespace_nowrap()
                .child(action.label),
        )
        .into_any_element()
}

/// The recessed sheet: sections divided by hairlines (`CardSheet`).
pub fn sheet(sections: Vec<AnyElement>, cx: &App) -> gpui::Div {
    let c = &cx.theme().colors;
    let border = c.border.default;
    v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(radius::SM)
        .border_1()
        .border_color(border)
        .bg(c.surface.well)
        .children(sections.into_iter().enumerate().map(move |(ix, section)| {
            div()
                .w_full()
                .min_w_0()
                .when(ix > 0, |el| el.border_t_1().border_color(border))
                .child(section)
        }))
}

/// A padded sheet section (`px-2.5 py-2`).
pub fn section() -> gpui::Div {
    v_flex().w_full().min_w_0().px_2p5().py_2()
}

/// A section's caption ("Command", "Output", "Result").
pub fn caption(text: impl Into<SharedString>, cx: &App) -> gpui::Div {
    div()
        .mb_1()
        .text_role(TextRole::Ui)
        .text_color(cx.theme().colors.text.muted)
        .child(text.into())
}

/// A section that only says something is absent ("No output.").
pub fn note(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    section()
        .text_role(TextRole::Ui)
        .text_color(cx.theme().colors.text.muted)
        .child(text.into())
        .into_any_element()
}

/// The error section, always last in the sheet (`CardSheetError`).
pub fn error_section(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let tone = cx.theme().status(Tone::Destructive);
    div()
        .w_full()
        .px_2p5()
        .py_2()
        .bg(tone.background)
        .text_role(TextRole::Code)
        .text_color(tone.fg)
        .child(super::super::select::slots::text(text, cx))
        .into_any_element()
}

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Whether a collapsible card's body is laid out.
struct BodyMount {
    collapsed: bool,
    /// Collapsing: the body stays until the height reaches zero.
    closing: bool,
}
type SettledHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ToolCard {
    id: ElementId,
    glyph: GlyphSpec,
    status_label: SharedString,
    badge: SharedString,
    arg: Option<PrimaryArg>,
    arg_pending: bool,
    sections: Vec<AnyElement>,
    meta: Vec<Chip>,
    actions: Vec<CardAction>,
    extra_actions: Option<AnyElement>,
    collapsible: Option<(bool, ToggleHandler)>,
    on_settled: Option<SettledHandler>,
}

impl ToolCard {
    /// `id` must come from the row's key, so motion state follows the row.
    pub fn new(id: impl Into<ElementId>, badge: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            glyph: GlyphSpec::new(Tone::Info),
            status_label: SharedString::default(),
            badge: badge.into(),
            arg: None,
            arg_pending: false,
            sections: Vec::new(),
            meta: Vec::new(),
            actions: Vec::new(),
            extra_actions: None,
            collapsible: None,
            on_settled: None,
        }
    }

    pub fn glyph(mut self, glyph: GlyphSpec) -> Self {
        self.glyph = glyph;
        self
    }

    /// Accessible description of the state ("Executing tool call").
    pub fn status_label(mut self, label: impl Into<SharedString>) -> Self {
        self.status_label = label.into();
        self
    }

    pub fn arg(mut self, arg: Option<PrimaryArg>) -> Self {
        self.arg = arg;
        self
    }

    /// The argument is not known yet (drafting): reserve its slot.
    pub fn arg_pending(mut self, pending: bool) -> Self {
        self.arg_pending = pending;
        self
    }

    /// A sheet section; the sheet shows when there is at least one.
    pub fn section(mut self, section: impl IntoElement) -> Self {
        self.sections.push(section.into_any_element());
        self
    }

    pub fn sections(mut self, sections: impl IntoIterator<Item = AnyElement>) -> Self {
        self.sections.extend(sections);
        self
    }

    pub fn meta(mut self, meta: impl IntoIterator<Item = Chip>) -> Self {
        self.meta.extend(meta);
        self
    }

    pub fn action(mut self, action: CardAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Transient controls at the footer's end (Approve / Deny, Send).
    pub fn extra_actions(mut self, actions: impl IntoElement) -> Self {
        self.extra_actions = Some(actions.into_any_element());
        self
    }

    /// Makes the header toggle the card; collapsed shows the header only,
    /// on one line. `on_toggle` receives the new collapsed state.
    pub fn collapsible(
        mut self,
        collapsed: bool,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.collapsible = Some((collapsed, Rc::new(on_toggle)));
        self
    }

    /// Called when the body's height comes to rest; the transcript then
    /// remeasures the row.
    pub fn on_settled(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_settled = Some(Rc::new(handler));
        self
    }
}

impl ToolCard {
    fn header_text(&self, single_line: bool, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let mono = |weight| gpui::Font {
            family: FONT_MONO.into(),
            weight,
            ..gpui::Font::default()
        };
        let glyph_indent = glyph_indent(cx);
        let indent = TextRun {
            len: glyph_indent.len(),
            font: gpui::Font {
                family: FONT_SANS.into(),
                ..gpui::Font::default()
            },
            color: c.text.default,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let run = |len, color: Hsla, weight| TextRun {
            len,
            font: mono(weight),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let Some(arg) = &self.arg else {
            let text = format!("{glyph_indent}{}", self.badge);
            let runs = vec![
                indent,
                run(self.badge.len(), c.text.default, FontWeight::SEMIBOLD),
            ];
            return div()
                .flex_none()
                .child(StyledText::new(text).with_runs(runs))
                .into_any_element();
        };
        // A collapsed header names the file, not its whole path.
        let arg_text: SharedString = match (&arg.open, single_line) {
            (Some(OpenTarget::Path { .. }), true) => basename(&arg.text).to_string().into(),
            _ => arg.text.clone(),
        };
        // The glyph sits over the indent, so a long argument wraps flush to
        // the card's left edge, as the web's inline header does.
        let text = format!("{glyph_indent}{} {}", self.badge, arg_text);
        let arg_start = glyph_indent.len() + self.badge.len() + 1;
        let arg_color = if arg.open.is_some() {
            c.text.accent
        } else {
            c.text.muted
        };
        let runs = vec![
            indent,
            run(
                arg_start - glyph_indent.len(),
                c.text.default,
                FontWeight::SEMIBOLD,
            ),
            run(text.len() - arg_start, arg_color, FontWeight::NORMAL),
        ];
        let styled = StyledText::new(text).with_runs(runs);
        let body = match arg.open.clone() {
            Some(target) => {
                let range = arg_start..arg_start + arg_text.len();
                InteractiveText::new(ElementId::Name("tool-arg".into()), styled)
                    .on_click(vec![range], move |_, _, cx| {
                        // The link alone: not also the header's toggle.
                        cx.stop_propagation();
                        target.open(cx)
                    })
                    .into_any_element()
            }
            None => styled.into_any_element(),
        };
        div()
            .flex_1()
            .min_w_0()
            .when(single_line, |el| {
                el.overflow_hidden().whitespace_nowrap().text_ellipsis()
            })
            .child(body)
            .into_any_element()
    }

    fn header(&self, cx: &App) -> AnyElement {
        let collapsed = self.collapsible.as_ref().is_some_and(|(c, _)| *c);
        let expanded = self.collapsible.as_ref().map(|(c, _)| !*c);
        let glyph = div()
            .absolute()
            .top_0()
            .left_0()
            .h(HEADER_LINE)
            .flex()
            .items_center()
            .child(
                div()
                    .relative()
                    .child(StatusGlyph::new("tool-glyph", self.glyph))
                    .when_some(expanded, |el, open| el.child(expand_badge(open, cx))),
            );
        h_flex()
            .relative()
            .items_start()
            .w_full()
            .min_w_0()
            .text_size(TextRole::Ui.size())
            .line_height(HEADER_LINE)
            .font_mono()
            .child(self.header_text(collapsed, cx))
            .when(self.arg_pending && self.arg.is_none(), |el| {
                el.child(div().h(HEADER_LINE).flex().items_center().ml_2().child(bar(
                    rems(10.),
                    rems(0.5),
                    cx,
                )))
            })
            .child(glyph)
            .into_any_element()
    }
}

/// The expand chevron worn on the glyph of a collapsible card
/// (`ExpandBadge`): shown while open, pointing down.
pub(in crate::views::transcript) fn expand_badge(open: bool, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    div()
        .absolute()
        .right(px(-5.))
        .bottom(px(-1.))
        .size(rems(0.75))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(c.surface.editor)
        .opacity(if open { 1. } else { 0. })
        .group_hover(TOGGLE_GROUP, |st| st.opacity(1.))
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(IconSize::XSmall)
            .color(TextColor::Default),
        )
        .into_any_element()
}

impl RenderOnce for ToolCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let description = self
            .meta
            .iter()
            .map(|chip| chip.text.as_ref())
            .collect::<Vec<_>>()
            .join(", ");
        let collapsed = self.collapsible.as_ref().is_some_and(|(c, _)| *c);
        // A collapsed card does not render its body (so its controls are not
        // tab stops), except while it is still closing.
        let mount = window.use_keyed_state(
            ElementId::Name(format!("{}:mount", self.id).into()),
            cx,
            |_, _| BodyMount {
                collapsed,
                closing: false,
            },
        );
        let mounted = mount.update(cx, |mount, _| {
            if collapsed && !mount.collapsed {
                mount.closing = true;
            }
            if !collapsed {
                mount.closing = false;
            }
            mount.collapsed = collapsed;
            !collapsed || mount.closing
        });
        let header = self.header(cx);
        let header: AnyElement = match &self.collapsible {
            Some((collapsed, toggle)) => {
                let toggle = toggle.clone();
                let collapsed = *collapsed;
                let name = format!(
                    "{} {} {}",
                    if collapsed { "Show" } else { "Hide" },
                    self.badge,
                    self.arg.as_ref().map_or("", |a| a.text.as_ref())
                );
                let c = &cx.theme().colors;
                let (hover, active, focus) = (c.ghost.hover, c.ghost.active, c.border.focused);
                div()
                    .id("tool-toggle")
                    .group(TOGGLE_GROUP)
                    .role(gpui::Role::Button)
                    .aria_label(name.trim().to_string())
                    .aria_expanded(!collapsed)
                    .tab_index(0)
                    .cursor_pointer()
                    .min_w_0()
                    .mx(rems(-0.25))
                    .px_1()
                    .py_0p5()
                    .rounded(radius::SM)
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .hover(move |st| st.bg(hover))
                    .active(move |st| st.bg(active))
                    .focus_visible(move |st| st.border_color(focus))
                    .on_click(move |_, window, cx| toggle(!collapsed, window, cx))
                    .child(header)
                    .into_any_element()
            }
            None => header,
        };

        let mut body: Vec<AnyElement> = Vec::new();
        if !mounted {
            // Nothing to lay out.
        } else if !self.sections.is_empty() {
            body.push(sheet(self.sections, cx).into_any_element());
        }
        let has_footer = mounted
            && (!self.meta.is_empty() || !self.actions.is_empty() || self.extra_actions.is_some());
        if has_footer {
            let meta = self.meta.into_iter().enumerate().map(|(ix, chip)| {
                render_chip(ElementId::Name(format!("chip-{ix}").into()), chip, cx)
            });
            let actions = self.actions.into_iter().enumerate().map(|(ix, action)| {
                render_action(ElementId::Name(format!("action-{ix}").into()), action)
            });
            body.push(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap_x_2p5()
                    .gap_y_1p5()
                    .child(h_flex().min_w_0().flex_wrap().gap_1p5().children(meta))
                    .child(
                        h_flex()
                            .ml_auto()
                            .min_w_0()
                            .flex_wrap()
                            .justify_end()
                            .gap_1p5()
                            .children(actions)
                            .children(self.extra_actions),
                    )
                    .into_any_element(),
            );
        }
        let has_body = !body.is_empty();
        let settled = self.on_settled.clone();
        let content = AnimatedSize::new("tool-body")
            .collapsed(collapsed || !has_body)
            .w_full()
            .on_settled(move |window, cx| {
                let closed = mount.update(cx, |mount, _| std::mem::take(&mut mount.closing));
                if closed {
                    window.refresh();
                }
                if let Some(handler) = &settled {
                    handler(window, cx);
                }
            })
            // Tighter to the header than the gap above it (`GAP_TOOL`), so
            // the header groups with its own body.
            .child(v_flex().w_full().gap_1p5().pt_1().children(body));

        v_flex()
            .id(self.id)
            .role(gpui::Role::Article)
            .aria_label(
                format!("{} {}", self.badge, self.status_label)
                    .trim()
                    .to_string(),
            )
            // The footer is unmounted while collapsed; its facts still read.
            .when(!description.is_empty(), |el| {
                el.aria_description(description)
            })
            .w_full()
            .min_w_0()
            .map(|el| match &self.collapsible {
                Some(_) if collapsed => el,
                Some(_) => el.pb_2(),
                None => el.py_0p5(),
            })
            .child(header)
            .child(content)
    }
}

#[cfg(test)]
#[path = "tests/card.rs"]
mod tests;
