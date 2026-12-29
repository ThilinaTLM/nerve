//! Notice rows: run status, background tasks, sub-agent and system events,
//! compaction. They reuse the tool card anatomy (`NoticeCard.svelte`: same
//! header, sheet, chips and footer); only the glyph family differs. The
//! presentation (`transcript::notice`) is ported from the web, so this only
//! maps it onto `ToolCard`.

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::messages::{MessageIntent, send};
use super::select::slots;
use super::tools::{
    CardAction, CardGlyph, Chip, GlyphSpec, OutputBlock, OutputKind, PrimaryArg, ToolCard,
};
use crate::transcript::notice::{
    NoticeActionKind, NoticeChip, NoticeDetails, NoticeGlyph, NoticeSection, NoticeTone,
};
use crate::transcript::rows::Notice;

/// The web's label for the details action, shared with tool cards.
use super::tools::presentation::chips::VIEW_TOOL_DETAILS_LABEL as VIEW_DETAILS;

fn tone(tone: NoticeTone) -> Tone {
    match tone {
        NoticeTone::Neutral => Tone::Neutral,
        NoticeTone::Info => Tone::Info,
        NoticeTone::Success => Tone::Success,
        NoticeTone::Warning => Tone::Warning,
        NoticeTone::Destructive => Tone::Destructive,
    }
}

fn glyph(glyph: NoticeGlyph) -> CardGlyph {
    match glyph {
        NoticeGlyph::Bell => CardGlyph::Bell,
        NoticeGlyph::BellDot => CardGlyph::BellDot,
        NoticeGlyph::BellRing => CardGlyph::BellRing,
        NoticeGlyph::Compaction => CardGlyph::Compaction,
        NoticeGlyph::Subagent => CardGlyph::Subagent,
        NoticeGlyph::Branch => CardGlyph::Branch,
        NoticeGlyph::CheckIn => CardGlyph::CheckIn,
        NoticeGlyph::System => CardGlyph::System,
    }
}

fn chip(chip: &NoticeChip) -> Chip {
    Chip::new(chip.text.clone())
        .tone(chip.tone.map_or(Tone::Neutral, tone))
        .mono(chip.mono)
}

fn section(id: &str, ix: usize, section: &NoticeSection, cx: &App) -> AnyElement {
    let block = OutputBlock::new(
        ElementId::Name(format!("{id}:section:{ix}").into()),
        section.text.clone(),
    )
    .live(section.live)
    .selectable(cx);
    let block = if section.terminal {
        block.terminal()
    } else {
        block.kind(OutputKind::Code(section.language.map(SharedString::from)))
    };
    let block = if section.tail { block.tail() } else { block };
    div()
        .w_full()
        .min_w_0()
        .px_2p5()
        .py_2()
        .child(block)
        .into_any_element()
}

/// A muted sentence in the sheet (the notice summary).
fn note(text: String, cx: &App) -> AnyElement {
    div()
        .w_full()
        .px_2p5()
        .py_2()
        .text_role(TextRole::Body)
        .text_color(cx.theme().colors.text.muted)
        .child(slots::text(text, cx))
        .into_any_element()
}

/// The failure text, last in the sheet (`CardSheetError`).
fn sheet_error(text: String, cx: &App) -> AnyElement {
    let status = cx.theme().status(Tone::Destructive);
    div()
        .w_full()
        .px_2p5()
        .py_2()
        .bg(status.background)
        .text_role(TextRole::Code)
        .text_color(status.fg)
        .child(slots::text(text, cx))
        .into_any_element()
}

/// A notice as a card. `id` comes from the row's key.
pub fn notice(id: &str, notice: &Notice, cx: &mut App) -> AnyElement {
    let mut card = ToolCard::new(
        ElementId::Name(format!("notice:{id}").into()),
        notice.badge.clone(),
    )
    .glyph(
        GlyphSpec::new(tone(notice.tone))
            .pulse(notice.busy)
            .glyph(Some(glyph(notice.glyph))),
    )
    .status_label(notice.status_label.clone())
    .arg(notice.arg.clone().map(|text| PrimaryArg {
        text: text.into(),
        open: None,
    }))
    .meta(notice.chips.iter().map(chip));
    if let Some(summary) = &notice.summary {
        card = card.section(note(summary.clone(), cx));
    }
    card = card.sections(
        notice
            .sections
            .iter()
            .enumerate()
            .map(|(ix, s)| section(id, ix, s, cx)),
    );
    if let Some(error) = &notice.error {
        card = card.section(sheet_error(error.clone(), cx));
    }
    match notice.action.as_ref().map(|a| (&a.kind, a)) {
        None => {}
        // A transient control, not a footer link (`CompactionNoticeCard`).
        Some((NoticeActionKind::CancelCompaction, action)) => {
            card = card.extra_actions(
                div()
                    .id(ElementId::Name(format!("notice:{id}:cancel-tip").into()))
                    .tooltip(Tooltip::text(action.aria_label.clone()))
                    .child(
                        IconButton::new(
                            ElementId::Name(format!("notice:{id}:cancel").into()),
                            IconName::X,
                            "Cancel compaction",
                        )
                        .on_click(|_, window, cx| {
                            send(MessageIntent::CancelCompaction, window, cx)
                        }),
                    ),
            );
        }
        Some((kind, action)) => {
            let kind = kind.clone();
            card = card.action(CardAction::new(
                action.label.clone(),
                action.aria_label.clone(),
                move |window, cx| match &kind {
                    NoticeActionKind::OpenConversation(id) => {
                        send(MessageIntent::OpenConversation(id.clone()), window, cx)
                    }
                    // The path comes from the text of a sub-agent's result: the
                    // file is shown, never handed to the system to run.
                    NoticeActionKind::OpenFile(path) => {
                        crate::files::open::open_path(path, None, cx)
                    }
                    NoticeActionKind::OpenTask(id) => {
                        send(MessageIntent::OpenTask(id.clone()), window, cx)
                    }
                    NoticeActionKind::CancelCompaction => {}
                },
            ));
        }
    }
    if let Some(details) = notice.details.clone() {
        card = card.action(CardAction::new(
            VIEW_DETAILS,
            format!("View {} details", notice.badge),
            move |window, cx| NoticeDetailsDialog::open(details.clone(), window, cx),
        ));
    }
    card.into_any_element()
}

/// A tool-result error without a call (`ToolResultErrorCard`).
pub fn tool_error(id: &str, message: &str, cx: &mut App) -> AnyElement {
    ToolCard::new(
        ElementId::Name(format!("notice:{id}").into()),
        "tool_result",
    )
    .glyph(GlyphSpec::new(Tone::Destructive))
    .status_label("Tool result error")
    .section(sheet_error(message.to_string(), cx))
    .into_any_element()
}

/// The full content behind a notice's six-line preview
/// (`NoticeDetailsDialog.svelte`).
struct NoticeDetailsDialog {
    focus: FocusHandle,
    details: NoticeDetails,
}

impl NoticeDetailsDialog {
    fn open(details: NoticeDetails, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self {
            focus: cx.focus_handle(),
            details,
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }
}

impl Focusable for NoticeDetailsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for NoticeDetailsDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let d = &self.details;
        let mut shell = DialogShell::new("notice-details", &self.focus, d.title.clone())
            .size(DialogSize::Default);
        if let Some(subject) = &d.description {
            shell = shell.context(subject.clone());
        }
        shell.child(
            div()
                .w_full()
                .min_w_0()
                .px_2()
                .py_1p5()
                .rounded(radius::MD)
                .bg(cx.theme().colors.surface.field)
                .child(
                    OutputBlock::new("notice-details-text", d.text.clone())
                        .kind(OutputKind::Code(d.language.map(SharedString::from)))
                        .expanded(true),
                ),
        )
    }
}
