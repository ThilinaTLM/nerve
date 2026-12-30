use std::cell::Cell;

use gpui::{Render, TestAppContext};

use super::*;
use crate::theme::{Theme, ThemeId};

/// Shows a loading overlay until it has content, as the file previews do.
struct Host {
    content: Option<Extent>,
    drawn: Rc<Cell<Option<Placement>>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let media = ZoomableMedia::new("media", "Image").max_fit_scale(1.);
        let Some(content) = self.content else {
            return media.overlay(div());
        };
        let drawn = self.drawn.clone();
        media.content(content.width, content.height, move |placement, _, _| {
            drawn.set(Some(placement));
            div().into_any_element()
        })
    }
}

/// The viewport is measured while drawing, when gpui drops notifications: the
/// view has to ask for the frame that shows the result itself.
#[gpui::test]
fn content_that_arrives_after_loading_is_drawn_without_input(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let drawn = Rc::new(Cell::new(None));
    let (host, cx) = cx.add_window_view(|_, _| Host {
        content: None,
        drawn: drawn.clone(),
    });
    let viewport = cx.update(|window, _| window.viewport_size());

    let mut show = |width, height| {
        host.update(cx, |host, cx| {
            host.content = Some(Extent { width, height });
            cx.notify();
        });
        cx.run_until_parked();
        drawn.take().map(|placement: Placement| placement.size)
    };
    // One frame of loading, as when a small picture decodes at once.
    assert_eq!(show(100., 50.), Some(size(px(100.), px(50.))));
    // Another picture in the same view is fitted anew.
    let fitted = viewport.width - px(FIT_PADDING * 2.);
    assert_eq!(show(10_000., 100.).map(|size| size.width), Some(fitted));
}

/// A view in a page that counts the finger scrolls that reach it.
struct Page {
    drawn: Rc<Cell<Option<Placement>>>,
    scrolled: Rc<Cell<usize>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (drawn, scrolled) = (self.drawn.clone(), self.scrolled.clone());
        div()
            .size_full()
            .on_scroll(move |_, _, _| scrolled.set(scrolled.get() + 1))
            .child(
                ZoomableMedia::new("media", "Image")
                    .wheel_zoom(true)
                    .content(4000., 4000., move |placement, _, _| {
                        drawn.set(Some(placement));
                        div()
                            .debug_selector(|| "picture".into())
                            .size_full()
                            .into_any_element()
                    }),
            )
    }
}

#[gpui::test]
fn a_finger_pans_what_is_larger_than_the_view(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let (drawn, scrolled) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(0)));
    let (_, cx) = cx.add_window_view(|_, _| Page {
        drawn: drawn.clone(),
        scrolled: scrolled.clone(),
    });
    cx.run_until_parked();
    let picture = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("picture").unwrap()
    };
    // Positions are from the middle of the view.
    let size = cx.update(|window, _| window.viewport_size());
    let middle = point(size.width / 2., size.height / 2.);
    let touch = |cx: &mut gpui::VisualTestContext, phase, x: f32, y: f32| {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position: middle + point(px(x), px(y)),
            predicted_position: None,
            force: None,
        });
    };
    let pinch = |cx: &mut gpui::VisualTestContext, phase, x: f32, delta| {
        cx.simulate_event(PinchEvent {
            position: middle + point(px(x), px(0.)),
            delta,
            phase,
            ..Default::default()
        });
    };
    use TouchPhase::{Ended, Moved, Started};

    // All of it is in view: the page scrolls and nothing zooms.
    let fitted = picture(cx);
    touch(cx, Started, 0., 0.);
    touch(cx, Moved, 0., -100.);
    // No fling, which the next touch would catch.
    touch(cx, TouchPhase::Cancelled, 0., -100.);
    assert_eq!(picture(cx), fitted);
    assert!(scrolled.take() > 0);

    pinch(cx, Started, 0., 0.);
    pinch(cx, Moved, 0., 2.);
    pinch(cx, Ended, 0., 0.);
    let zoomed = picture(cx);
    assert!(zoomed.size.width > fitted.size.width * 2.);

    // Freely, not along one axis, and the page stays.
    touch(cx, Started, 0., 0.);
    touch(cx, Moved, -20., 30.);
    let panned = picture(cx);
    assert_eq!(panned.origin - zoomed.origin, point(px(-20.), px(30.)));

    // A second finger lands: the first one's moves do not count, the middle of
    // both does, and the pan goes on from there without a jump.
    pinch(cx, Started, 0., 0.);
    touch(cx, Moved, -60., 30.);
    assert_eq!(picture(cx), panned);
    pinch(cx, Moved, 10., 0.);
    pinch(cx, Ended, 10., 0.);
    let moved = picture(cx);
    assert_eq!(moved.origin.x - panned.origin.x, px(10.));
    touch(cx, Moved, -65., 30.);
    assert_eq!(picture(cx).origin.x - moved.origin.x, px(-5.));
    touch(cx, Ended, -65., 30.);
    assert_eq!(scrolled.get(), 0);

    // A double tap fits it again.
    for _ in 0..2 {
        touch(cx, Started, 0., 0.);
        touch(cx, Ended, 0., 0.);
    }
    assert_eq!(picture(cx), fitted);
}
