//! The floating media transport shared by [`AudioView`](super::audio_view)
//! and [`VideoView`](super::video_view): play/pause, the timeline, elapsed
//! over total, mute with a volume slider and a speed menu. It is a `fill`
//! [`FloatingToolbar`] for the `bottom` anchor; its timeline and slider sit
//! in the bar itself (docs/ui/floating-toolbars.md).

use gpui::prelude::*;
use gpui::{Context, SharedString, Window, div, px, rems};
use nerve_ui::prelude::*;

use super::clock::format_time;

pub const SPEEDS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// Seconds an arrow key moves the timeline, and Page Up/Down.
const SEEK_STEP: f64 = 5.;
const SEEK_JUMP: f64 = 10.;

/// What the bar shows.
#[derive(Debug, Clone)]
pub struct TransportState {
    pub playing: bool,
    pub position: f64,
    /// 0 while unknown (the timeline is disabled).
    pub duration: f64,
    pub volume: f32,
    pub muted: bool,
    pub speed: f32,
    pub failed: bool,
    pub speed_menu_open: bool,
}

/// What the bar can do to its view.
pub trait TransportControls: Sized + 'static {
    fn toggle_play(&mut self, cx: &mut Context<Self>);
    fn seek_to(&mut self, seconds: f64, cx: &mut Context<Self>);
    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>);
    fn toggle_mute(&mut self, cx: &mut Context<Self>);
    fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>);
    fn speed_menu_open(&self) -> bool;
    fn set_speed_menu_open(&mut self, open: bool, cx: &mut Context<Self>);
}

fn eid(id: &str, part: &str) -> gpui::ElementId {
    gpui::ElementId::Name(format!("{id}-{part}").into())
}

pub fn speed_label(speed: f32) -> String {
    if speed.fract() == 0. {
        format!("{speed:.0}×")
    } else {
        format!("{speed}×")
    }
}

pub fn transport_bar<V: TransportControls>(
    id: &'static str,
    state: &TransportState,
    cx: &mut Context<V>,
) -> FloatingToolbar {
    let known = state.duration.is_finite() && state.duration > 0.;
    let silent = state.muted || state.volume <= 0.;
    let volume_icon = if silent {
        IconName::VolumeX
    } else if state.volume < 0.5 {
        IconName::Volume1
    } else {
        IconName::Volume2
    };
    let position = state
        .position
        .min(if known { state.duration } else { f64::MAX });
    let fraction = if known {
        (position / state.duration) as f32
    } else {
        0.
    };
    let time = format!(
        "{} / {}",
        format_time(position, state.duration),
        if known {
            format_time(state.duration, state.duration)
        } else {
            "–:––".into()
        }
    );
    let value_text: SharedString = format!(
        "{} of {}",
        format_time(position, state.duration),
        format_time(state.duration, state.duration)
    )
    .into();
    let duration = state.duration;
    let step = if known {
        (SEEK_STEP / duration) as f32
    } else {
        0.
    };
    let page = if known {
        (SEEK_JUMP / duration) as f32
    } else {
        0.
    };

    let play = FloatingToolbarButton::new(
        eid(id, "play"),
        if state.playing { "Pause" } else { "Play" },
    )
    .icon(if state.playing {
        IconName::Pause
    } else {
        IconName::Play
    })
    .shortcut("Space")
    .disabled(state.failed)
    .on_click(cx.listener(|this: &mut V, _, _, cx| this.toggle_play(cx)));

    let timeline = Slider::new(eid(id, "timeline"), "Seek", fraction)
        .value_text(value_text)
        .steps(step, page)
        .commit_on_release()
        .disabled(!known || state.failed)
        .on_change({
            let this = cx.entity().downgrade();
            move |fraction, _, cx| {
                let _ = this.update(cx, |v, cx| v.seek_to(fraction as f64 * duration, cx));
            }
        });

    let mute = FloatingToolbarButton::new(eid(id, "mute"), if silent { "Unmute" } else { "Mute" })
        .icon(volume_icon)
        .shortcut("M")
        .on_click(cx.listener(|this: &mut V, _, _, cx| this.toggle_mute(cx)));

    let volume = Slider::new(
        eid(id, "volume"),
        "Volume",
        if silent { 0. } else { state.volume },
    )
    .value_text(format!("{}%", (state.volume * 100.).round()))
    .steps(0.05, 0.1)
    .on_change({
        let this = cx.entity().downgrade();
        move |v, _, cx| {
            let _ = this.update(cx, |view, cx| view.set_volume(v, cx));
        }
    });

    let open = state.speed_menu_open;
    let speed = state.speed;
    let entity = cx.entity().downgrade();
    let dismiss = entity.clone();
    let speed_button = Popover::new(
        eid(id, "speed-popover"),
        FloatingToolbarButton::new(eid(id, "speed"), "Playback speed")
            .text(speed_label(speed))
            .pressed(open)
            .on_click(cx.listener(|this: &mut V, _, _, cx| {
                let open = this.speed_menu_open();
                this.set_speed_menu_open(!open, cx);
            })),
    )
    .placement(PopoverPlacement::AboveEnd)
    .when(open, |p| {
        let entries = SPEEDS
            .iter()
            .map(|&s| {
                let entity = entity.clone();
                let item = MenuEntry::item(speed_label(s), move |_, cx| {
                    let _ = entity.update(cx, |v, cx| {
                        v.set_speed(s, cx);
                        v.set_speed_menu_open(false, cx);
                    });
                });
                if (s - speed).abs() < 0.001 {
                    item.icon(IconName::Check)
                } else {
                    item
                }
            })
            .collect();
        p.content(ContextMenu::new("media-speed-menu", entries).aria_label("Playback speed"))
    })
    .on_dismiss(move |_, cx| {
        let _ = dismiss.update(cx, |v, cx| v.set_speed_menu_open(false, cx));
    });

    FloatingToolbar::new(eid(id, "bar"), "Media controls")
        .fill()
        .group(
            FloatingToolbarGroup::new()
                .grow()
                .child(play)
                .child(div().flex_1().min_w(px(80.)).flex().child(timeline))
                .child(FloatingToolbarText::new(time)),
        )
        .group(
            FloatingToolbarGroup::new()
                .child(mute)
                .child(div().w(rems(5.)).pr_2().flex().child(volume)),
        )
        .group(FloatingToolbarGroup::new().child(speed_button))
}

/// Space and M, for views that hold focus.
pub fn handle_key<V: TransportControls>(
    view: &mut V,
    key: &str,
    _window: &mut Window,
    cx: &mut Context<V>,
) -> bool {
    match key {
        "space" => view.toggle_play(cx),
        "m" => view.toggle_mute(cx),
        _ => return false,
    }
    true
}
