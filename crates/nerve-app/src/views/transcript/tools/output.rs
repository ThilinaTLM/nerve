//! `OutputBlock`: tool output in a card sheet (`ToolOutputBlock` and
//! `ResultCodeBlock` on the web). Collapsed it shows the first or last
//! [`COLLAPSED_LINES`] logical lines in a box that grows with its content up
//! to that many rows and then clips (a tail keeps its newest row in view).
//! Terminal output gets ANSI colours, a diff gets per-line tones, code gets
//! syntax colours. Live output fades its appended text in.

use std::ops::Range;
use web_time::Instant;

use gpui::{
    App, ElementId, Font, FontStyle, FontWeight, Hsla, IntoElement, ParentElement, Rems,
    RenderOnce, Rgba, SharedString, StrikethroughStyle, Styled, StyledText, TextRun,
    UnderlineStyle, Window, div, prelude::FluentBuilder, px, rems,
};
use nerve_ui::motion::ChunkFade;
use nerve_ui::prelude::*;
use nerve_ui::selection::{Rows, TextKind, TextSlot};
use nerve_ui::style::FONT_MONO;
use nerve_ui::theme::Colors;

use super::super::select::slots;
use super::ansi::{self, AnsiColor, AnsiStyle};
use super::presentation::{COLLAPSED_LINES, tail_logical_text};
use crate::markdown::highlight;

/// Code and diff rows: `TextRole::Code`.
const CODE_LINE: Rems = TextRole::Code.line_height();
/// Terminal rows are denser (`--terminal-line-height`: 1.3em of
/// `TextRole::Code`, rounded up to 17px).
const TERMINAL_LINE: Rems = rems(1.0625);
/// `.ansi-dim`.
const DIM_ALPHA: f32 = 0.68;

#[derive(Clone, Debug, PartialEq)]
pub enum OutputKind {
    /// Process output with ANSI escapes.
    Terminal,
    /// A unified diff: `+`, `-`, `@@` and file header lines are toned.
    Diff,
    /// Source in a language from `markdown::highlight` (`None`: plain).
    Code(Option<SharedString>),
}

/// Which end a collapsed block keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Head,
    Tail,
}

/// The first `count` logical lines.
pub fn head_lines(text: &str, count: usize) -> &str {
    let mut seen = 0;
    for (ix, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            seen += 1;
            if seen == count {
                return &text[..ix];
            }
        }
    }
    text
}

#[derive(IntoElement)]
pub struct OutputBlock {
    id: ElementId,
    text: SharedString,
    kind: OutputKind,
    direction: Direction,
    /// `None` shows everything (the tool call page).
    lines: Option<usize>,
    live: bool,
    slot: Option<TextSlot>,
}

impl OutputBlock {
    /// `id` keys the fade state; derive it from the row's key.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            kind: OutputKind::Code(None),
            direction: Direction::Head,
            lines: Some(COLLAPSED_LINES),
            live: false,
            slot: None,
        }
    }

    pub fn kind(mut self, kind: OutputKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn terminal(self) -> Self {
        self.kind(OutputKind::Terminal)
    }

    pub fn diff(self) -> Self {
        self.kind(OutputKind::Diff)
    }

    /// Highlight as `language` (a fence word or `language_for_path`).
    pub fn language(self, language: Option<impl Into<SharedString>>) -> Self {
        self.kind(OutputKind::Code(language.map(Into::into)))
    }

    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    pub fn tail(self) -> Self {
        self.direction(Direction::Tail)
    }

    /// Lets the shown text be selected, as the next text of the card being
    /// built.
    pub fn selectable(mut self, cx: &App) -> Self {
        self.slot = slots::block(cx);
        self
    }

    /// Show every line, unclipped.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.lines = if expanded {
            None
        } else {
            Some(COLLAPSED_LINES)
        };
        self
    }

    /// The text is still growing: appended text fades in, and code stays plain
    /// until it is complete (each chunk would be parsed anew and flicker).
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }
}

/// The fade of one live block, keyed by its element id.
struct LiveFade {
    fade: ChunkFade,
    epoch: Instant,
}

impl RenderOnce for OutputBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let visible: SharedString = match (self.lines, self.direction) {
            (None, _) => self.text.clone(),
            (Some(n), Direction::Tail) => tail_logical_text(&self.text, n).to_string().into(),
            (Some(n), Direction::Head) => head_lines(&self.text, n).to_string().into(),
        };
        // Offsets from the start of the whole text, so that a selection stays
        // put while a live tail moves on.
        let base = match self.direction {
            Direction::Tail => self
                .text
                .trim_end()
                .len()
                .saturating_sub(visible.trim_end().len()),
            Direction::Head => 0,
        };
        let (text, mut runs) = match &self.kind {
            OutputKind::Terminal => {
                let parsed = ansi::parse(&visible);
                let runs = terminal_runs(parsed.text.len(), &parsed.spans, &colors);
                (SharedString::from(parsed.text), runs)
            }
            OutputKind::Diff => {
                let runs = diff_runs(&visible, &colors);
                (visible, runs)
            }
            OutputKind::Code(language) => {
                let spans = language
                    .as_ref()
                    .filter(|_| !self.live)
                    .and_then(|lang| highlight::highlighted(&visible, lang, cx));
                let runs = match spans {
                    Some(spans) => code_runs(&visible, &spans, cx),
                    None => vec![run(visible.len(), colors.syntax.plain)],
                };
                (visible, runs)
            }
        };

        // Appended text fades in; a tail window that drops leading lines
        // keeps its chunks. Frames are requested only while a chunk fades.
        let reduce_motion = cx.reduce_motion();
        let fade = window.use_keyed_state(self.id.clone(), cx, |_, _| LiveFade {
            fade: ChunkFade::new(&text),
            epoch: Instant::now(),
        });
        let (segments, settles) = fade.update(cx, |state, _| {
            let now = state.epoch.elapsed();
            state.fade.update(&text, now);
            if !self.live || reduce_motion {
                state.fade.settle();
            }
            let segments = state.fade.segments(0..text.len(), now);
            (segments, state.fade.settles_at().is_some_and(|at| at > now))
        });
        if settles {
            window.request_animation_frame();
        }
        if !segments.is_empty() {
            runs = apply_fades(runs, segments.iter().map(|s| (s.range.clone(), s.alpha)));
        }

        let line = match self.kind {
            OutputKind::Terminal => TERMINAL_LINE,
            _ => CODE_LINE,
        };
        let tail = self.direction == Direction::Tail;
        let rows = self
            .lines
            .map(|n| if tail { Rows::Last(n) } else { Rows::First(n) });
        let styled = StyledText::new(text.clone()).with_runs(runs);
        let layout = styled.layout().clone();
        div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .when(tail, |el| el.justify_end())
            .when_some(self.lines, |el, n| el.max_h(line * n as f32))
            .text_size(TextRole::Code.size())
            .line_height(line)
            .font_mono()
            .child(slots::join(
                styled.into_any_element(),
                layout,
                self.slot,
                TextKind::Code,
                text,
                base,
                rows,
            ))
    }
}

fn mono(weight: FontWeight, style: FontStyle) -> Font {
    Font {
        family: FONT_MONO.into(),
        weight,
        style,
        ..Font::default()
    }
}

fn run(len: usize, color: Hsla) -> TextRun {
    TextRun {
        len,
        font: mono(FontWeight::NORMAL, FontStyle::Normal),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// The tone of one diff line (`diffLineTone`).
fn diff_color(line: &str, colors: &Colors) -> Hsla {
    if line.starts_with("@@") {
        colors.info.fg
    } else if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") {
        colors.text.muted
    } else if line.starts_with('+') {
        colors.success.fg
    } else if line.starts_with('-') {
        colors.destructive.fg
    } else {
        colors.syntax.plain
    }
}

fn diff_runs(text: &str, colors: &Colors) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    for line in text.split_inclusive('\n') {
        let color = diff_color(line, colors);
        match runs.last_mut() {
            Some(last) if last.color == color => last.len += line.len(),
            _ => runs.push(run(line.len(), color)),
        }
    }
    runs
}

/// Linear sRGB mix, `share` of `b`.
fn mix(a: Hsla, b: Hsla, share: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let lerp = |x: f32, y: f32| x + (y - x) * share;
    Hsla::from(Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    })
}

/// The themed palette slot (`terminal-output.css`).
fn palette_fg(slot: u8, c: &Colors) -> Hsla {
    let fg = c.text.default;
    match slot {
        0 => mix(c.surface.editor, fg, 0.28),
        1 => c.destructive.fg,
        2 => c.success.fg,
        3 => c.warning.fg,
        4 => c.info.fg,
        5 => mix(c.destructive.fg, c.info.fg, 0.55),
        6 => mix(c.success.fg, c.info.fg, 0.70),
        7 | 15 => fg,
        8 => c.text.muted,
        9 => mix(fg, c.destructive.fg, 0.82),
        10 => mix(fg, c.success.fg, 0.82),
        11 => mix(fg, c.warning.fg, 0.82),
        12 => mix(fg, c.info.fg, 0.82),
        13 => mix(c.destructive.fg, c.info.fg, 0.45),
        _ => mix(c.success.fg, c.info.fg, 0.55),
    }
}

fn palette_bg(slot: u8, c: &Colors) -> Hsla {
    let well = c.surface.well;
    match slot % 8 {
        0 => mix(well, c.text.default, 0.18),
        1 => mix(well, c.destructive.fg, 0.28),
        2 => mix(well, c.success.fg, 0.28),
        3 => mix(well, c.warning.fg, 0.28),
        4 => mix(well, c.info.fg, 0.28),
        5 => mix(c.destructive.fg, c.info.fg, 0.18),
        6 => mix(c.success.fg, c.info.fg, 0.18),
        _ => mix(well, c.text.default, 0.10),
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    Hsla::from(Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    })
}

fn ansi_run(len: usize, style: &AnsiStyle, c: &Colors) -> TextRun {
    let resolve_fg = |color: AnsiColor| match color {
        AnsiColor::Palette(slot) => palette_fg(slot, c),
        AnsiColor::Rgb(r, g, b) => rgb(r, g, b),
    };
    let resolve_bg = |color: AnsiColor| match color {
        AnsiColor::Palette(slot) => palette_bg(slot, c),
        AnsiColor::Rgb(r, g, b) => rgb(r, g, b),
    };
    let mut color = style.fg.map_or(c.syntax.plain, resolve_fg);
    let mut background = style.bg.map(resolve_bg);
    if style.inverse {
        color = c.surface.well;
        background = Some(c.text.default);
    }
    if style.dim {
        color = color.opacity(DIM_ALPHA);
    }
    if style.hidden {
        color = color.opacity(0.);
    }
    let weight = if style.bold {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    let font_style = if style.italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    TextRun {
        len,
        font: mono(weight, font_style),
        color,
        background_color: background,
        underline: style.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        strikethrough: style.strike.then(|| StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
    }
}

/// One line of process output as styled text: ANSI escapes become runs in
/// the themed palette, and `tone` replaces the default text colour (stderr,
/// warnings). For views that draw output a line at a time (the log view).
pub fn terminal_line(
    text: &str,
    tone: Option<Hsla>,
    colors: &Colors,
) -> (SharedString, Vec<TextRun>) {
    let parsed = ansi::parse(text);
    let mut runs = terminal_runs(parsed.text.len(), &parsed.spans, colors);
    if let Some(tone) = tone {
        for run in &mut runs {
            if run.color == colors.syntax.plain {
                run.color = tone;
            }
        }
    }
    (SharedString::from(parsed.text), runs)
}

/// The runs of `len` bytes of text styled by `spans`.
pub fn terminal_runs(len: usize, spans: &[(Range<usize>, AnsiStyle)], c: &Colors) -> Vec<TextRun> {
    let plain = AnsiStyle::default();
    let mut runs = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for (range, style) in spans {
        if range.start > at {
            runs.push(ansi_run(range.start - at, &plain, c));
        }
        runs.push(ansi_run(range.len(), style, c));
        at = range.end;
    }
    if at < len || runs.is_empty() {
        runs.push(ansi_run(len - at, &plain, c));
    }
    runs
}

/// Splits `runs` at the fading ranges and scales their alpha, so syntax and
/// ANSI colours fade too (ascending, non-overlapping ranges).
pub fn apply_fades(
    runs: Vec<TextRun>,
    fades: impl IntoIterator<Item = (Range<usize>, f32)>,
) -> Vec<TextRun> {
    let fades: Vec<(Range<usize>, f32)> = fades.into_iter().collect();
    let mut out = Vec::with_capacity(runs.len() + fades.len() * 2);
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let mut at = start;
        for (range, alpha) in &fades {
            let (s, e) = (range.start.max(at), range.end.min(end));
            if s >= e {
                continue;
            }
            if s > at {
                out.push(TextRun {
                    len: s - at,
                    ..run.clone()
                });
            }
            let mut faded = run.clone();
            faded.len = e - s;
            faded.color = faded.color.opacity(*alpha);
            out.push(faded);
            at = e;
        }
        if end > at {
            out.push(TextRun {
                len: end - at,
                ..run
            });
        }
        start = end;
    }
    out
}

#[cfg(test)]
#[path = "tests/output.rs"]
mod tests;
