//! A code block: a language label, a Copy button that confirms for
//! [`COPIED_DURATION`], horizontal scrolling for long lines, and syntax
//! colours supplied by the caller (Markdown and tool views compute them with
//! `markdown::highlight`; this crate only knows the roles).

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Font, FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, StyledText,
    TextRun, Window, div,
};

use crate::components::{Button, ButtonStyle, IconButton};
use crate::icon::IconName;
use crate::selection::{Selectable, SourceMap, TextKind, TextSlot};
use crate::style::{ControlSize, StyledExt, TextRole, mono_font, radius};
use crate::theme::{ActiveTheme, SyntaxColors, Tone};

/// How long the Copy button shows "Copied".
pub const COPIED_DURATION: Duration = Duration::from_millis(1500);

/// A token's meaning; [`SyntaxColors`] decides the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyntaxRole {
    Variable,
    Punctuation,
    Comment,
    Keyword,
    String,
    Number,
    Function,
    Type,
    Property,
    Added,
    Removed,
    Changed,
    Link,
    Strong,
    Emphasis,
}

impl SyntaxRole {
    pub fn color(self, syntax: &SyntaxColors) -> Hsla {
        match self {
            SyntaxRole::Variable => syntax.variable,
            SyntaxRole::Punctuation => syntax.punctuation,
            SyntaxRole::Comment => syntax.comment,
            SyntaxRole::Keyword => syntax.keyword,
            SyntaxRole::String => syntax.string,
            SyntaxRole::Number => syntax.number,
            SyntaxRole::Function => syntax.function,
            SyntaxRole::Type => syntax.r#type,
            SyntaxRole::Property => syntax.property,
            SyntaxRole::Added => syntax.added,
            SyntaxRole::Removed => syntax.removed,
            SyntaxRole::Changed => syntax.changed,
            SyntaxRole::Link => syntax.link,
            SyntaxRole::Strong | SyntaxRole::Emphasis => syntax.plain,
        }
    }

    fn weight(self) -> FontWeight {
        match self {
            SyntaxRole::Strong => FontWeight::SEMIBOLD,
            _ => FontWeight::NORMAL,
        }
    }

    fn style(self) -> FontStyle {
        match self {
            SyntaxRole::Comment | SyntaxRole::Emphasis => FontStyle::Italic,
            _ => FontStyle::Normal,
        }
    }
}

/// Highlighted byte ranges of a code string: ascending, non-overlapping.
pub type SyntaxSpans = Arc<[(Range<usize>, SyntaxRole)]>;

/// Text runs that colour `code` by `spans` in the monospace font. Ranges
/// outside `code` or off a char boundary are ignored.
pub fn code_runs(code: &str, spans: &[(Range<usize>, SyntaxRole)], cx: &App) -> Vec<TextRun> {
    let syntax = &cx.theme().colors.syntax;
    let font = |weight, style| Font {
        family: mono_font().into(),
        weight,
        style,
        ..Font::default()
    };
    let run = |len, color, weight, style| TextRun {
        len,
        font: font(weight, style),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let plain = |len| run(len, syntax.plain, FontWeight::NORMAL, FontStyle::Normal);
    let mut runs = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for (range, role) in spans {
        if range.start < at
            || range.end > code.len()
            || range.is_empty()
            || !code.is_char_boundary(range.start)
            || !code.is_char_boundary(range.end)
        {
            continue;
        }
        if range.start > at {
            runs.push(plain(range.start - at));
        }
        runs.push(run(
            range.len(),
            role.color(syntax),
            role.weight(),
            role.style(),
        ));
        at = range.end;
    }
    if at < code.len() {
        runs.push(plain(code.len() - at));
    }
    runs
}

/// Whether the Copy button is showing its confirmation.
struct Copied(bool);

#[derive(IntoElement)]
pub struct CodeBlock {
    id: gpui::ElementId,
    code: SharedString,
    language: Option<SharedString>,
    spans: Option<SyntaxSpans>,
    selectable: Option<(TextSlot, SourceMap)>,
}

impl CodeBlock {
    pub fn new(id: impl Into<gpui::ElementId>, code: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            code: code.into(),
            language: None,
            spans: None,
            selectable: None,
        }
    }

    /// The label shown in the header.
    pub fn language(mut self, language: Option<SharedString>) -> Self {
        self.language = language.filter(|l| !l.is_empty());
        self
    }

    /// Makes the code part of the selection: `map` says where each byte of the
    /// code came from in the slot's source.
    pub fn selectable(mut self, slot: Option<TextSlot>, map: SourceMap) -> Self {
        self.selectable = slot.map(|slot| (slot, map));
        self
    }

    /// Highlighted ranges; plain text while `None`.
    pub fn highlights(mut self, spans: Option<SyntaxSpans>) -> Self {
        self.spans = spans;
        self
    }
}

impl RenderOnce for CodeBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let copied = window.use_keyed_state((self.id.clone(), "copied"), cx, |_, _| Copied(false));
        let is_copied = copied.read(cx).0;
        let group: SharedString = format!("code-block-{:?}", self.id).into();

        let code = self.code.clone();
        let copy = {
            let copied = copied.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
                copied.update(cx, |state, cx| {
                    state.0 = true;
                    cx.notify();
                });
                let copied = copied.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(COPIED_DURATION).await;
                    copied.update(cx, |state, cx| {
                        state.0 = false;
                        cx.notify();
                    });
                })
                .detach();
            }
        };
        let copy_button = if is_copied {
            Button::new((self.id.clone(), "copy"), "Copied")
                .icon(IconName::Check)
                .style(ButtonStyle::Tinted(Tone::Success))
                .size(ControlSize::Compact)
                .on_click(copy)
                .into_any_element()
        } else {
            IconButton::new((self.id.clone(), "copy"), IconName::Copy, "Copy code")
                .size(ControlSize::Compact)
                .visible_on_hover(group.clone())
                .on_click(copy)
                .into_any_element()
        };
        // Copy is hidden until the block is hovered (as on the web) or the
        // button is focused; the confirmation stays visible.
        let copy_slot = div().flex_none().child(copy_button);

        let runs = match &self.spans {
            Some(spans) => code_runs(&self.code, spans, cx),
            None => code_runs(&self.code, &[], cx),
        };
        let text = if self.code.is_empty() {
            StyledText::new(" ").into_any_element()
        } else {
            let text = StyledText::new(self.code.clone()).with_runs(runs);
            match self.selectable {
                Some((slot, map)) => {
                    let layout = text.layout().clone();
                    Selectable::new(
                        text.into_any_element(),
                        layout,
                        slot,
                        TextKind::Code,
                        self.code.clone(),
                        map,
                    )
                    .into_any_element()
                }
                None => text.into_any_element(),
            }
        };

        div()
            .id(self.id.clone())
            .group(group)
            .relative()
            .v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(radius::SM)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.well)
            .child(match self.language {
                Some(language) => div()
                    .h_flex()
                    .justify_between()
                    .pl_2p5()
                    .pr_1()
                    .pt_0p5()
                    .child(
                        div()
                            .text_role(TextRole::Caption)
                            .text_color(c.text.muted)
                            .child(language),
                    )
                    .child(copy_slot)
                    .into_any_element(),
                None => div()
                    .absolute()
                    .top_1()
                    .right_1()
                    .child(copy_slot)
                    .into_any_element(),
            })
            .child(
                div()
                    .id((self.id, "scroll"))
                    .overflow_x_scroll()
                    // Otherwise a vertical wheel over the code scrolls it
                    // sideways.
                    .restrict_scroll_to_axis()
                    // A row, so the code keeps its one-line width and
                    // overflows instead of being sized to the block.
                    .flex()
                    .px_2p5()
                    .py_1p5()
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_role(TextRole::Code)
                            .text_color(c.syntax.plain)
                            .child(text),
                    ),
            )
    }
}
