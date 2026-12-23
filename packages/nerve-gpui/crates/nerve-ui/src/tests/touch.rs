use std::cell::RefCell;

use gpui::{
    Context, LongPressEvent, Modifiers, MouseButton, Render, TestAppContext, TouchPhase, div,
    point, px,
};

use super::*;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// A noting row in a panel, both with a menu: x < 50 is the inner one.
struct Nested(Log);

impl Render for Nested {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let note = |name: &'static str| {
            let log = self.0.clone();
            move |_: &Point<Pixels>, _: &mut Window, _: &mut App| log.borrow_mut().push(name)
        };
        div().size_full().on_menu_gesture(note("panel")).child(
            div()
                .w(px(50.))
                .h(px(50.))
                .before_menu_gesture(note("before"))
                .child(div().w(px(20.)).h(px(20.)).on_menu_gesture(note("row"))),
        )
    }
}

#[gpui::test]
fn the_innermost_menu_takes_a_long_press(cx: &mut TestAppContext) {
    let log = Log::default();
    let (_, cx) = cx.add_window_view(|_, _| Nested(log.clone()));
    let mut press = |x: f32| {
        let at = point(px(x), px(10.));
        for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended] {
            cx.simulate_event(LongPressEvent {
                phase,
                start_position: at,
                position: at,
            });
        }
        log.take()
    };
    assert_eq!(press(10.), ["row"]);
    assert_eq!(press(30.), ["before", "panel"]);
    assert_eq!(press(80.), ["panel"]);
    cx.simulate_mouse_down(
        point(px(80.), px(10.)),
        MouseButton::Right,
        Modifiers::default(),
    );
    assert_eq!(log.take(), ["panel"]);
}
