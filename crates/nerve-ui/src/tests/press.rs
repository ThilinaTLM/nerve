use gpui::{
    InteractiveElement, Modifiers, ParentElement, Render, ScrollDelta, TestAppContext, div, point,
};

use super::*;

/// A card with a button at its left, which record their levels.
struct Card;

thread_local! {
    static LEVELS: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
}

impl Render for Card {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("card")
            .relative()
            .size_full()
            .child(press_area(|level, _, _, _| {
                LEVELS.set((level, LEVELS.get().1))
            }))
            .child(
                div()
                    .id("button")
                    .relative()
                    .size(px(50.))
                    .child(press_area(|level, _, _, _| {
                        LEVELS.set((LEVELS.get().0, level))
                    })),
            )
    }
}

fn land(x: f32, cx: &mut gpui::VisualTestContext) {
    let at = point(px(x), px(10.));
    cx.simulate_event(TouchDragEvent {
        phase: TouchPhase::Started,
        start_position: at,
        position: at,
    });
}

fn after(time: Duration, cx: &mut gpui::VisualTestContext) -> (f32, f32) {
    cx.executor().advance_clock(time);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    LEVELS.get()
}

#[gpui::test]
fn a_touch_shows_on_the_innermost_control_until_it_ends(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Card);
    land(80., cx);
    assert_eq!(after(FADE_IN, cx), (1., 0.));
    cx.simulate_event(ScrollEvent {
        position: point(px(80.), px(10.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(9.))),
        ..Default::default()
    });
    assert_eq!(after(FADE_OUT, cx), (0., 0.), "it became a scroll");

    land(10., cx);
    assert_eq!(after(FADE_IN, cx), (0., 1.));
    cx.simulate_mouse_up(
        point(px(10.), px(10.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(after(FADE_OUT, cx), (0., 0.), "the finger lifted");

    land(10., cx);
    after(LONGEST, cx);
    assert_eq!(after(FADE_OUT, cx), (0., 0.), "the touch was cancelled");
}
