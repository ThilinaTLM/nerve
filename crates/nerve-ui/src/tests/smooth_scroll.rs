use std::time::Duration;

use gpui::{
    Context, InteractiveElement, ParentElement, Render, ScrollHandle, StatefulInteractiveElement,
    TestAppContext, VisualTestContext, div,
};

use super::*;

struct Page {
    smooth: SmoothScroll,
    scroll: ScrollHandle,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.smooth.layer()).child(
            div()
                .id("page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(div().h(px(10_000.))),
        )
    }
}

fn open(cx: &mut TestAppContext) -> (ScrollHandle, &mut VisualTestContext) {
    let scroll = ScrollHandle::new();
    let handle = scroll.clone();
    let (_, cx) = cx.add_window_view(|_, _| Page {
        smooth: SmoothScroll::default(),
        scroll,
    });
    (handle, cx)
}

fn wheel(cx: &mut VisualTestContext, delta: ScrollDelta) {
    cx.simulate_event(ScrollEvent {
        position: point(px(50.), px(50.)),
        delta,
        ..Default::default()
    });
}

const NOTCH: ScrollDelta = ScrollDelta::Lines(Point { x: 0., y: -3. });

fn frames(cx: &mut VisualTestContext, count: usize) {
    for _ in 0..count {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
}

fn top(scroll: &ScrollHandle) -> f32 {
    -f32::from(scroll.offset().y)
}

#[gpui::test]
fn a_notch_scrolls_its_whole_distance_over_several_frames(cx: &mut TestAppContext) {
    let (scroll, cx) = open(cx);
    let notch = cx.update(|window, _| f32::from(window.line_height()) * 3.);
    wheel(cx, NOTCH);
    let first = top(&scroll);
    assert!(first > 0. && first < notch / 2., "{first}");
    frames(cx, 3);
    assert!(top(&scroll) > first && top(&scroll) < notch);
    frames(cx, 20);
    assert!((top(&scroll) - notch).abs() < 0.1, "{}", top(&scroll));
}

#[gpui::test]
fn pixels_and_reduced_motion_scroll_at_once(cx: &mut TestAppContext) {
    let (scroll, cx) = open(cx);
    wheel(cx, ScrollDelta::Pixels(point(px(0.), px(-30.))));
    assert_eq!(top(&scroll), 30.);
    let notch = cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        f32::from(window.line_height()) * 3.
    });
    wheel(cx, NOTCH);
    assert_eq!(top(&scroll), 30. + notch);
}

#[gpui::test]
fn the_rest_is_dropped_when_the_pointer_leaves(cx: &mut TestAppContext) {
    let (scroll, cx) = open(cx);
    wheel(cx, NOTCH);
    let first = top(&scroll);
    cx.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    frames(cx, 20);
    assert_eq!(top(&scroll), first);
}
