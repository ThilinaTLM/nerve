//! `ConversationItem`: a conversation in a list, as the Conversations panel
//! and a pull request's linked conversations show it: an activity glyph, a
//! two-line title with its age, and a second line for what needs the user
//! and tags. The owner draws the row around it and handles its clicks.

use std::rc::Rc;

use gpui::{
    AnyElement, App, FontWeight, HighlightStyle, IntoElement, ParentElement, RenderOnce, Styled,
    StyledText, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryReferencesItem as Reference,
    ConversationSummaryReferencesItemRelationship as Relationship,
};
use nerve_ui::components::Badge;
use nerve_ui::phone::touch_sizes;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::activity::{Indicator, pending_input_title};
use crate::conversation_list as model;
use crate::views::launchpad::ProjectAvatar;

#[derive(IntoElement)]
pub struct ConversationItem {
    conversation: Rc<ConversationSummary>,
    indicator: Indicator,
    open: bool,
    faded: bool,
    highlight: Vec<usize>,
    tags: Vec<AnyElement>,
    avatar: Option<ProjectAvatar>,
}

impl ConversationItem {
    pub fn new(conversation: Rc<ConversationSummary>, indicator: Indicator) -> Self {
        Self {
            conversation,
            indicator,
            open: false,
            faded: false,
            highlight: Vec::new(),
            tags: Vec::new(),
            avatar: None,
        }
    }

    /// The conversation has a tab.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Muted title, for older conversations.
    pub fn faded(mut self, faded: bool) -> Self {
        self.faded = faded;
        self
    }

    /// Matched character indexes in the plain title, while searching.
    pub fn highlight(mut self, highlight: Vec<usize>) -> Self {
        self.highlight = highlight;
        self
    }

    /// Adds to the second line, after the status.
    pub fn tags(mut self, tags: impl IntoIterator<Item = AnyElement>) -> Self {
        self.tags.extend(tags);
        self
    }

    /// Leads with the project's logo, in a phone's lists across projects.
    pub fn avatar(mut self, avatar: ProjectAvatar) -> Self {
        self.avatar = Some(avatar);
        self
    }
}

impl ConversationItem {
    /// What a phone's card shows: the title with room to read, then the state
    /// in words, the tags and the age.
    fn card_content(self, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let conv = &self.conversation;
        let title = model::plain_title(&conv.title);
        let highlight = HighlightStyle {
            background_color: Some(c.text.accent.opacity(0.3)),
            ..Default::default()
        };
        let highlights = highlight_ranges(&title, &self.highlight)
            .into_iter()
            .map(|range| (range, highlight));
        let badge = state_badge(conv, self.indicator);
        let has_meta = badge.is_some() || !self.tags.is_empty();
        let quiet = self.faded || conv.completed_at.is_some();
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap_3()
            .children(self.avatar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .line_clamp(2)
                                    .line_height(rems(1.3))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if quiet { c.text.row } else { c.text.default })
                                    .child(StyledText::new(title).with_highlights(highlights)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_role(TextRole::Caption)
                                    .line_height(rems(1.3))
                                    .text_color(c.text.muted)
                                    .child(model::relative_time(model::last_prompt_at(conv))),
                            ),
                    )
                    .children(has_meta.then(|| {
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .gap_2()
                            .text_role(TextRole::Caption)
                            .text_color(c.text.muted)
                            .children(badge)
                            .children(self.tags)
                    })),
            )
            .into_any_element()
    }
}

/// The state in words, coloured; an idle conversation has none to tell.
pub fn state_label(
    conv: &ConversationSummary,
    indicator: Indicator,
) -> Option<(String, TextColor)> {
    status_label(conv, indicator).or_else(|| {
        let (text, color) = match indicator {
            Indicator::Running => ("Working", Tone::Info.into()),
            Indicator::AwaitingAsync => ("Waiting", Tone::Info.into()),
            Indicator::ResultReady => ("New reply", Tone::Success.into()),
            Indicator::Completed => ("Done", TextColor::Muted),
            _ => return None,
        };
        Some((text.into(), color))
    })
}

fn state_badge(conv: &ConversationSummary, indicator: Indicator) -> Option<Badge> {
    let badge = Badge::new(state_label(conv, indicator)?.0);
    Some(match indicator {
        Indicator::NeedsUser => badge.tone(Tone::Warning).icon(IconName::Bell),
        Indicator::Error => badge.tone(Tone::Destructive),
        Indicator::Running | Indicator::AwaitingAsync => badge.tone(Tone::Info),
        Indicator::ResultReady => badge.tone(Tone::Success),
        Indicator::Completed => badge.icon(IconName::Check),
        _ => badge,
    })
}

impl RenderOnce for ConversationItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        if touch_sizes() {
            return self.card_content(cx);
        }
        let c = &cx.theme().colors;
        let conv = &self.conversation;
        let title = model::plain_title(&conv.title);
        let status = status_label(conv, self.indicator);
        let highlight = HighlightStyle {
            background_color: Some(c.text.accent.opacity(0.3)),
            color: Some(c.text.default),
            ..Default::default()
        };
        let highlights = highlight_ranges(&title, &self.highlight)
            .into_iter()
            .map(|range| (range, highlight));
        let meta = (status.is_some() || !self.tags.is_empty()).then(|| {
            h_flex()
                .min_w_0()
                .gap_2p5()
                .text_role(TextRole::Caption)
                .text_color(c.text.muted)
                .children(status.map(|(text, color)| {
                    div()
                        .flex_none()
                        .child(Label::new(text).role(TextRole::Caption).color(color))
                }))
                .children(self.tags)
        });
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap_2()
            .text_role(TextRole::Ui)
            .child(
                div()
                    .flex_none()
                    .w(rems(0.875))
                    .h(rems(1.))
                    .h_flex()
                    .justify_center()
                    .child(glyph(self.indicator, self.open, c)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_color(if self.faded {
                                        c.text.muted
                                    } else {
                                        c.text.default
                                    })
                                    .text_ellipsis()
                                    // The web's `leading-4`: list titles wrap
                                    // tighter than prose.
                                    .line_height(rems(1.))
                                    .line_clamp(2)
                                    .child(StyledText::new(title).with_highlights(highlights)),
                            )
                            .child(
                                div().flex_none().child(
                                    Label::new(model::relative_time(model::last_prompt_at(conv)))
                                        .role(TextRole::Caption)
                                        .color(TextColor::Muted),
                                ),
                            ),
                    )
                    .children(meta),
            )
            .into_any_element()
    }
}

/// What the row's tooltip and accessible name say: the full title, linked
/// items, state, sub-agents, the time of the last prompt and the id.
pub fn tooltip_lines(conv: &ConversationSummary, indicator: Indicator) -> Vec<String> {
    let mut lines = vec![model::plain_title(&conv.title)];
    lines.extend(conv.references.iter().map(model::reference_description));
    lines.push(match &conv.pending_input {
        Some(p) => pending_input_title(&conv.id, p),
        None => indicator.label().to_string(),
    });
    lines.push(format!("{} sub-agents", conv.child_count));
    lines.push(model::exact_time(model::last_prompt_at(conv)));
    lines.push(conv.id.clone());
    lines
}

/// The rail glyph: a ring when idle (filled while its tab is open), a dot
/// while running, otherwise the state's icon.
pub fn glyph(indicator: Indicator, open: bool, c: &nerve_ui::theme::Colors) -> AnyElement {
    let dot = |size: f32, color: gpui::Hsla| {
        div()
            .size(rems(size))
            .rounded_full()
            .bg(color)
            .into_any_element()
    };
    let icon = |name, color: TextColor| {
        Icon::new(name)
            .size(IconSize::XSmall)
            .color(color)
            .into_any_element()
    };
    match indicator {
        Indicator::Idle if open => dot(0.625, c.text.muted),
        Indicator::Idle => div()
            .size(rems(0.75))
            .rounded_full()
            .border_1()
            .border_color(c.text.muted)
            .into_any_element(),
        Indicator::Running => StatusDot::new(Tone::Info)
            .size(rems(0.625))
            .pulse(true)
            .into_any_element(),
        Indicator::ResultReady => dot(0.625, c.success.fg),
        Indicator::NeedsUser => icon(IconName::Bell, Tone::Warning.into()),
        Indicator::AwaitingAsync => icon(IconName::ClockAlert, Tone::Info.into()),
        Indicator::Error => icon(IconName::TriangleAlert, Tone::Destructive.into()),
        Indicator::Aborted => icon(IconName::CircleStop, TextColor::Muted),
        Indicator::Completed => icon(IconName::CircleCheck, TextColor::Muted),
    }
}

/// The second-line label for states the user must act on.
fn status_label(conv: &ConversationSummary, indicator: Indicator) -> Option<(String, TextColor)> {
    match indicator {
        Indicator::NeedsUser => {
            let text = conv
                .pending_input
                .as_ref()
                .map(|p| pending_input_title(&conv.id, p))
                .unwrap_or_default()
                .to_lowercase();
            let label = if text.ends_with("plan ready for review") {
                "Plan"
            } else if text.ends_with("question for you") {
                "Question"
            } else {
                "Approval"
            };
            Some((label.into(), Tone::Warning.into()))
        }
        Indicator::Error => Some(("Failed".into(), Tone::Destructive.into())),
        Indicator::Aborted => Some(("Stopped".into(), TextColor::Muted)),
        _ => None,
    }
}

/// A linked pull request or issue: `label` after the icon of its kind.
pub fn reference_tag(label: String, r: &Reference, matched: bool, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let icon = match (r.kind.as_str(), &r.relationship) {
        ("pull_request", Relationship::Created) => IconName::GitPullRequestCreateArrow,
        ("pull_request", _) => IconName::GitPullRequest,
        ("issue", Relationship::Created) => IconName::CirclePlus,
        ("issue", _) => IconName::CircleDot,
        _ => IconName::Hash,
    };
    h_flex()
        .min_w_0()
        .gap_1()
        .rounded(radius::SM)
        .when(matched, |el| {
            el.px_0p5()
                .bg(c.text.accent.opacity(0.3))
                .text_color(c.text.default)
        })
        .child(
            Icon::new(icon)
                .size(IconSize::XSmall)
                .color(TextColor::Muted),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// Character indexes to contiguous byte ranges of `text`.
fn highlight_ranges(text: &str, indexes: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (ci, (bi, ch)) in text.char_indices().enumerate() {
        if indexes.binary_search(&ci).is_err() {
            continue;
        }
        let end = bi + ch.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == bi => last.end = end,
            _ => ranges.push(bi..end),
        }
    }
    ranges
}
