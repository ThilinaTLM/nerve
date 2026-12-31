//! Floating chrome of panes and tab pages (ui-kit's `floating-toolbar`):
//! a [`FloatingLayer`] with five anchors, [`FloatingToolbar`]s of
//! [`FloatingToolbarGroup`]s holding [`FloatingToolbarButton`]s and
//! [`FloatingToolbarText`] readouts, [`FloatingPanel`] for fields and
//! [`FloatingNotice`] for lasting status.
//!
//! Put a pane's actions in a toolbar on the layer; do not build absolutely
//! positioned bars. Presses and wheel input on floating items never reach
//! the (often pannable) content underneath.

use std::time::Duration;
use web_time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
    rems,
};

use crate::components::{ButtonLike, ButtonStyle, IconButton};
use crate::icon::{Icon, IconName, Spinner};
use crate::label::TextColor;
use crate::motion::{CUBIC_OUT, EASE_IN, ENTER, MotionProfile, TOOLBAR_REVEAL, Tween};
use crate::phone::touch_sizes;
use crate::style::{
    ControlSize, Elevation, FONT_SANS, IconSize, StyledExt, TextRole, h_flex, radius, v_flex,
};
use crate::theme::{ActiveTheme, Tone};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Gap between a floating layer's items and the pane edge. Content that
/// lines up with the bars (a media picture) insets itself by the same amount.
pub const FLOATING_INSET: Rems = rems(0.75);

/// The height of a horizontal [`FloatingToolbar`]: its buttons, padding and
/// border. Content that scrolls clear of a bar leaves this and
/// [`FLOATING_INSET`] free.
pub fn floating_toolbar_height(rem_size: Pixels) -> Pixels {
    (ControlSize::Small.height() + rems(0.25)).to_pixels(rem_size) + px(2.)
}

/// The shared surface of bars, panels and notices. Chrome is always in the
/// UI font, whatever the content under it uses (the code editor is mono).
fn surface<E: Styled>(el: E, cx: &App) -> E {
    el.elevation(Elevation::Elevated, cx)
        .rounded(radius::LG)
        .font_family(FONT_SANS)
}

/// Overlay for the floating chrome of a page, preview or panel. Place it as
/// the last child of a `relative` box that fills the frame, next to the
/// content. Each anchor stacks its items away from its edge:
///
/// - `top_start`: identity and view choice;
/// - `top_end`: actions on the content (copy, download, full screen);
/// - `bottom_start`: notices;
/// - `bottom_end`: spatial navigation (zoom);
/// - `bottom`: full width below the bottom corners (a media transport).
///
/// The anchors of an edge share a wrapping row, so in a narrow pane the end
/// anchor drops below the start anchor instead of overlapping it. The layer
/// itself takes no pointer input; only its items do.
#[derive(IntoElement, Default)]
pub struct FloatingLayer {
    top_start: Vec<AnyElement>,
    top_start_below: Vec<AnyElement>,
    top_end: Vec<AnyElement>,
    top_end_below: Vec<AnyElement>,
    bottom_start: Vec<AnyElement>,
    bottom_end: Vec<AnyElement>,
    bottom: Vec<AnyElement>,
    idle: bool,
    fade_id: Option<ElementId>,
}

/// How far an idle layer has faded, for the time since `idle` last changed.
/// Fading out takes the exit duration, fading in the enter duration, with the
/// motion tokens' easings; reduced motion snaps. Returns the opacity and
/// whether the fade is still running.
pub(crate) fn idle_opacity(
    idle: bool,
    since_change: Option<Duration>,
    reduce_motion: bool,
) -> (f32, bool) {
    let rest = if idle { 0. } else { 1. };
    let Some(elapsed) = since_change.filter(|_| !reduce_motion) else {
        return (rest, false);
    };
    let (duration, easing) = if idle {
        (MotionProfile::Standard.exit(), EASE_IN)
    } else {
        (MotionProfile::Compact.enter(), ENTER)
    };
    if elapsed >= duration {
        return (rest, false);
    }
    let t = easing.ease(elapsed.as_secs_f32() / duration.as_secs_f32());
    (if idle { 1. - t } else { t }, true)
}

/// Per-layer fade state.
struct IdleFade {
    idle: bool,
    changed: Option<Instant>,
}

impl FloatingLayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A bar at the top start. Bars of one top anchor sit side by side and
    /// wrap when the pane is narrow.
    pub fn top_start(mut self, item: impl IntoElement) -> Self {
        self.top_start.push(item.into_any_element());
        self
    }

    /// A panel (find, go to page) under the top-start bars.
    pub fn top_start_below(mut self, item: impl IntoElement) -> Self {
        self.top_start_below.push(item.into_any_element());
        self
    }

    /// A bar at the top end; see [`Self::top_start`].
    pub fn top_end(mut self, item: impl IntoElement) -> Self {
        self.top_end.push(item.into_any_element());
        self
    }

    /// A panel (find, go to line) under the top-end bars.
    pub fn top_end_below(mut self, item: impl IntoElement) -> Self {
        self.top_end_below.push(item.into_any_element());
        self
    }

    pub fn bottom_start(mut self, item: impl IntoElement) -> Self {
        self.bottom_start.push(item.into_any_element());
        self
    }

    pub fn bottom_end(mut self, item: impl IntoElement) -> Self {
        self.bottom_end.push(item.into_any_element());
        self
    }

    pub fn bottom(mut self, item: impl IntoElement) -> Self {
        self.bottom.push(item.into_any_element());
        self
    }

    /// Hides every anchor (auto-hide while media plays).
    pub fn idle(mut self, idle: bool) -> Self {
        self.idle = idle;
        self
    }

    /// Fades the layer in and out when [`Self::idle`] changes. `id` keeps
    /// the fade's state, so it must be stable and unique in its window;
    /// without it the layer snaps.
    pub fn fade_id(mut self, id: impl Into<ElementId>) -> Self {
        self.fade_id = Some(id.into());
        self
    }
}

impl RenderOnce for FloatingLayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (opacity, hidden) = match &self.fade_id {
            Some(id) => {
                let state = window.use_keyed_state(id.clone(), cx, |_, _| IdleFade {
                    idle: self.idle,
                    changed: None,
                });
                state.update(cx, |fade, _| {
                    if fade.idle != self.idle {
                        fade.idle = self.idle;
                        fade.changed = Some(Instant::now());
                    }
                });
                let changed = state.read(cx).changed;
                let (opacity, running) = idle_opacity(
                    self.idle,
                    changed.map(|at| at.elapsed()),
                    cx.reduce_motion(),
                );
                if running {
                    window.request_animation_frame();
                }
                // Inert once fully faded out.
                (opacity, self.idle && !running)
            }
            None => (1., self.idle),
        };
        let anchor = |items: Vec<AnyElement>| {
            (!items.is_empty()).then(|| v_flex().max_w_full().min_w_0().gap_2().children(items))
        };
        // Top anchors: a wrapping row of bars, then panels stacked under it.
        let top_anchor = |bars: Vec<AnyElement>, below: Vec<AnyElement>, end: bool| {
            (!bars.is_empty() || !below.is_empty()).then(|| {
                v_flex()
                    .max_w_full()
                    .min_w_0()
                    .gap_2()
                    .when(end, |a| a.ml_auto().items_end())
                    .when(!end, |a| a.items_start())
                    .children((!bars.is_empty()).then(|| {
                        h_flex()
                            .max_w_full()
                            .flex_wrap()
                            .items_start()
                            .gap_2()
                            .when(end, |r| r.justify_end())
                            .children(bars)
                    }))
                    .children(below)
            })
        };
        let top = (!self.top_start.is_empty()
            || !self.top_start_below.is_empty()
            || !self.top_end.is_empty()
            || !self.top_end_below.is_empty())
        .then(|| {
            h_flex()
                .flex_wrap()
                .items_start()
                .justify_between()
                .gap_2()
                .children(top_anchor(self.top_start, self.top_start_below, false))
                .children(top_anchor(self.top_end, self.top_end_below, true))
        });
        let corners = (!self.bottom_start.is_empty() || !self.bottom_end.is_empty()).then(|| {
            h_flex()
                .flex_wrap()
                .items_end()
                .justify_between()
                .gap_2()
                .children(anchor(self.bottom_start).map(|a| a.flex_col_reverse().items_start()))
                .children(
                    anchor(self.bottom_end).map(|a| a.ml_auto().flex_col_reverse().items_end()),
                )
        });
        let bottom = anchor(self.bottom).map(|a| a.w_full().flex_col_reverse().items_stretch());
        v_flex()
            .absolute()
            .inset_0()
            .p(FLOATING_INSET)
            .justify_between()
            .gap_2()
            .when(hidden, |el| el.invisible())
            .when(opacity < 1., |el| el.opacity(opacity))
            .child(div().children(top))
            .child(v_flex().gap_2().children(corners).children(bottom))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Horizontal,
    /// Icon-only bars (zoom in the bottom-end anchor).
    Vertical,
}

/// A bar of controls on a [`FloatingLayer`] anchor; it positions nothing
/// itself. Holds [`FloatingToolbarGroup`]s; the bar draws the dividers
/// between them.
#[derive(IntoElement)]
pub struct FloatingToolbar {
    id: ElementId,
    label: SharedString,
    orientation: Orientation,
    reveal_group: Option<SharedString>,
    fill: bool,
    groups: Vec<FloatingToolbarGroup>,
    reveals: Option<FloatingToolbarReveals>,
}

impl FloatingToolbar {
    /// `label` is the accessible name ("Image controls").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            orientation: Orientation::Horizontal,
            reveal_group: None,
            fill: false,
            groups: Vec::new(),
            reveals: None,
        }
    }

    pub fn vertical(mut self) -> Self {
        self.orientation = Orientation::Vertical;
        self
    }

    /// Quiet until the pane (an element with `.group(group)`) is hovered.
    pub fn reveal_on_hover(mut self, group: impl Into<SharedString>) -> Self {
        self.reveal_group = Some(group.into());
        self
    }

    /// Stretches across the anchor (the media transport in `bottom`).
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    pub fn group(mut self, group: FloatingToolbarGroup) -> Self {
        if !group.children.is_empty() {
            self.groups.push(group);
        }
        self
    }

    /// Buttons at the end of a horizontal bar that come and go.
    pub fn reveals(mut self, reveals: FloatingToolbarReveals) -> Self {
        self.reveals = Some(reveals);
        self
    }
}

impl RenderOnce for FloatingToolbar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let vertical = self.orientation == Orientation::Vertical;
        let line = cx.theme().colors.border.default;
        let divider = move || {
            let rule = div().flex_none().bg(line);
            if vertical {
                rule.h(px(1.)).w(rems(1.)).my_0p5()
            } else {
                rule.w(px(1.)).h(rems(1.)).mx_0p5()
            }
        };
        let mut bar = surface(div(), cx)
            .id(self.id)
            .role(Role::Toolbar)
            .aria_label(self.label)
            .flex()
            .items_center()
            .p_0p5()
            .gap_0p5()
            .when(vertical, |el| el.flex_col())
            .when(self.fill, |el| el.w_full())
            .when_some(self.reveal_group.filter(|_| !touch_sizes()), |el, group| {
                // The bar occludes the pane, so the pane is not hovered while
                // the pointer is on the bar.
                el.opacity(0.)
                    .group_hover(group, |st| st.opacity(1.))
                    .hover(|st| st.opacity(1.))
            })
            // Presses and the wheel stay on the bar, off the content below.
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (ix, group) in self.groups.into_iter().enumerate() {
            if ix > 0 {
                bar = bar.child(divider());
            }
            let row = if vertical { v_flex() } else { h_flex() };
            bar = bar.child(
                row.id(ix)
                    .items_center()
                    .gap_0p5()
                    .when(group.grow, |el| el.flex_1().min_w_0())
                    .when_some(group.label, |el, label| {
                        el.role(Role::Group).aria_label(label)
                    })
                    .children(group.children),
            );
        }
        bar.children(self.reveals)
    }
}

/// The last group of a [`FloatingToolbar`], whose buttons show only while
/// they are of use. Each grows in from no width and collapses out, and the
/// divider before them with the first and last. Pass every button always,
/// with whether it shows.
#[derive(IntoElement)]
pub struct FloatingToolbarReveals {
    id: ElementId,
    label: SharedString,
    buttons: Vec<(bool, FloatingToolbarButton)>,
}

impl FloatingToolbarReveals {
    /// `label` is the group's accessible name ("Output navigation").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            buttons: Vec::new(),
        }
    }

    /// An icon button, in a fixed order.
    pub fn button(mut self, shown: bool, button: FloatingToolbarButton) -> Self {
        self.buttons.push((shown, button));
        self
    }
}

impl RenderOnce for FloatingToolbarReveals {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let any = self.buttons.iter().any(|(shown, _)| *shown);
        let targets: Vec<f32> = std::iter::once(any)
            .chain(self.buttons.iter().map(|(shown, _)| *shown))
            .map(|shown| if shown { 1. } else { 0. })
            .collect();
        let start = targets.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| {
            start.into_iter().map(Tween::at).collect::<Vec<_>>()
        });
        let (now, still) = (cx.background_executor().now(), cx.reduce_motion());
        let grown: Vec<f32> = state.update(cx, |tweens, _| {
            tweens.resize_with(targets.len(), Tween::default);
            let frames = tweens.iter_mut().zip(&targets);
            frames
                .map(|(tween, target)| {
                    let frame = tween.frame(now, *target, TOOLBAR_REVEAL, CUBIC_OUT, still);
                    if frame.animating {
                        window.request_animation_frame();
                    }
                    frame.value
                })
                .collect()
        });
        // Each part holds the gap before it, so nothing is left when it is gone.
        let gap = rems(0.125);
        let part = |grown: f32, width: Rems, child: AnyElement| {
            (grown > 0.).then(|| {
                h_flex()
                    .flex_none()
                    .justify_end()
                    .when(grown < 1., |el| {
                        el.w(rems(width.0 * grown)).overflow_hidden().opacity(grown)
                    })
                    .when(grown >= 1., |el| el.w(width))
                    .child(child)
            })
        };
        let rule = div().flex_none().w(px(1.)).h(rems(1.)).mr(gap).bg(cx
            .theme()
            .colors
            .border
            .default);
        let mut row = h_flex()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .flex_none()
            // Takes back the bar's own gap.
            .ml(-gap)
            .children(part(grown[0], rems(0.4375), rule.into_any_element()));
        for ((_, button), grown) in self.buttons.into_iter().zip(&grown[1..]) {
            let width = ControlSize::Small.height() + gap;
            row = row.children(part(*grown, width, button.into_any_element()));
        }
        row
    }
}

/// Related controls inside a [`FloatingToolbar`].
#[derive(Default)]
pub struct FloatingToolbarGroup {
    label: Option<SharedString>,
    grow: bool,
    children: Vec<AnyElement>,
}

impl FloatingToolbarGroup {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the free width of a `fill` bar (the timeline of a media
    /// transport).
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    /// Accessible name when the group is a meaningful set ("Zoom").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl ParentElement for FloatingToolbarGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

/// The button of a floating bar or panel: icon-only (or short text) with a
/// tooltip that names it and shows its shortcut. `pressed` makes it a
/// toggle with the selected treatment.
#[derive(IntoElement)]
pub struct FloatingToolbarButton {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    text: Option<SharedString>,
    shortcut: Option<SharedString>,
    pressed: Option<bool>,
    disabled: bool,
    busy: bool,
    destructive: bool,
    compact: bool,
    indicator: Option<(Tone, SharedString)>,
    on_click: Option<ClickHandler>,
}

impl FloatingToolbarButton {
    /// `label` is the tooltip and accessible name.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            text: None,
            shortcut: None,
            pressed: None,
            disabled: false,
            busy: false,
            destructive: false,
            compact: false,
            indicator: None,
            on_click: None,
        }
    }

    /// A dot on the button's top-end corner for a state worth noticing
    /// (unsaved changes, a failed save). `state` is the words for it
    /// ("unsaved changes", the error): they join the accessible name and the
    /// tooltip, because the dot alone says nothing to a screen reader.
    pub fn indicator(mut self, tone: Tone, state: impl Into<SharedString>) -> Self {
        self.indicator = Some((tone, state.into()));
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Short visible text instead of an icon ("232%"); horizontal bars only.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Shown in the tooltip ("F", "Ctrl+0").
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Makes it a toggle.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Swaps the icon for a spinner and blocks activation.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// 18 px with a small icon, for toggles inside a field (find options).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for FloatingToolbarButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let pressed = self.pressed.unwrap_or(false);
        let mut name: SharedString = match &self.text {
            Some(text) if text != &self.label => format!("{text}, {}", self.label).into(),
            _ => self.label.clone(),
        };
        let mut tip = self.label.clone();
        if let Some((_, state)) = &self.indicator {
            name = format!("{name}, {state}").into();
            tip = format!("{tip} ({state})").into();
        }
        let color = if self.disabled || self.busy {
            TextColor::Disabled
        } else if pressed {
            TextColor::Accent
        } else {
            TextColor::Muted
        };
        let mut button = ButtonLike::new(self.id, name)
            .style(if self.destructive {
                ButtonStyle::GhostDestructive
            } else {
                ButtonStyle::Ghost
            })
            .size(if self.compact {
                ControlSize::Compact
            } else {
                ControlSize::Small
            })
            .selected(pressed)
            .disabled(self.disabled || self.busy)
            .tooltip(tip, self.shortcut);
        if let Some(pressed) = self.pressed {
            button = button.toggled(pressed);
        }
        if self.text.is_none() {
            button = button.square();
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(handler);
        }
        let content = if self.busy {
            Spinner::new()
                .size(IconSize::Small)
                .color(TextColor::Muted)
                .into_any_element()
        } else if let Some(text) = self.text {
            div()
                .min_w(rems(2.5))
                .text_center()
                .text_color(color.hsla(cx))
                .child(text)
                .into_any_element()
        } else if let Some(icon) = self.icon {
            Icon::new(icon)
                .size(if self.compact {
                    IconSize::XSmall
                } else {
                    IconSize::Small
                })
                .color(color)
                .into_any_element()
        } else {
            div().into_any_element()
        };
        let dot = self.indicator.map(|(tone, _)| {
            let c = cx.theme();
            let color = match tone {
                Tone::Brand | Tone::Neutral => c.colors.text.accent,
                tone => c.status(tone).fg,
            };
            div()
                .absolute()
                .top(px(-3.))
                .right(px(-4.))
                .size(px(8.))
                .rounded_full()
                .bg(color)
                .border_1()
                .border_color(c.colors.surface.elevated)
        });
        button.child(div().relative().flex_none().child(content).children(dot))
    }
}

/// A readout in a bar or panel (dimensions, match count), as tall as the
/// controls so mixed rows stay aligned.
#[derive(IntoElement)]
pub struct FloatingToolbarText {
    text: SharedString,
    destructive: bool,
}

impl FloatingToolbarText {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            destructive: false,
        }
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

impl RenderOnce for FloatingToolbarText {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        h_flex()
            .h(ControlSize::Small.height())
            .min_w_0()
            .flex_none()
            .px_1p5()
            .text_role(TextRole::Ui)
            .text_color(if self.destructive {
                c.destructive.fg
            } else {
                c.text.muted
            })
            .child(self.text)
    }
}

/// Widths of a [`FloatingPanel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FloatingPanelSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// The expanded sibling of a bar, for inline tasks with fields (find,
/// filter, go to line). Fields go only here, never on a toolbar.
#[derive(IntoElement)]
pub struct FloatingPanel {
    id: ElementId,
    label: SharedString,
    size: FloatingPanelSize,
    children: Vec<AnyElement>,
}

impl FloatingPanel {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: FloatingPanelSize::default(),
            children: Vec::new(),
        }
    }

    pub fn size(mut self, size: FloatingPanelSize) -> Self {
        self.size = size;
        self
    }
}

impl ParentElement for FloatingPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for FloatingPanel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = match self.size {
            FloatingPanelSize::Small => rems(20.),
            FloatingPanelSize::Medium => rems(24.),
            FloatingPanelSize::Large => rems(28.),
        };
        surface(div(), cx)
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label)
            .w(width)
            .max_w_full()
            .p_0p5()
            .v_flex()
            .gap_1()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(self.children)
    }
}

/// A lasting status of the pane ("Previewing unsaved changes"), usually in
/// the bottom-start anchor.
#[derive(IntoElement)]
pub struct FloatingNotice {
    id: ElementId,
    text: SharedString,
    warning: bool,
    action: Option<AnyElement>,
    on_dismiss: Option<ClickHandler>,
}

impl FloatingNotice {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            warning: false,
            action: None,
            on_dismiss: None,
        }
    }

    pub fn warning(mut self) -> Self {
        self.warning = true;
        self
    }

    /// One small action (a ghost small button).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Shows a dismiss button.
    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for FloatingNotice {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let trailing = self.action.is_some() || self.on_dismiss.is_some();
        let dismiss_id = (self.id.clone(), "dismiss");
        surface(h_flex(), cx)
            .id(self.id)
            .role(Role::Status)
            .max_w_full()
            .gap_1p5()
            .py_0p5()
            .pl_2()
            .when(trailing, |el| el.pr_0p5())
            .when(!trailing, |el| el.pr_2p5())
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .occlude()
            .child(
                Icon::new(if self.warning {
                    IconName::TriangleAlert
                } else {
                    IconName::Info
                })
                .size(IconSize::Small)
                .color(if self.warning {
                    Tone::Warning
                } else {
                    Tone::Info
                }),
            )
            .child(div().min_w_0().truncate().py_1().child(self.text))
            .children(self.action)
            .when_some(self.on_dismiss, |el, handler| {
                el.child(IconButton::new(dismiss_id, IconName::X, "Dismiss").on_click(handler))
            })
    }
}

#[cfg(test)]
#[path = "tests/floating.rs"]
mod tests;
