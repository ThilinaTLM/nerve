use std::cell::Cell;

use gpui::{Context, KeyUpEvent, Keystroke, Render, TestAppContext, VisualTestContext};

use super::*;
use crate::theme::{Theme, ThemeId};

struct Host(Rc<Cell<usize>>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.0.clone();
        ConfirmButton::new("stop", IconName::Square, "Stop", move |_, _| {
            count.set(count.get() + 1)
        })
    }
}

fn press(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
}

#[gpui::test]
fn only_a_second_click_in_time_confirms(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let count = Rc::new(Cell::new(0));
    let host = Host(count.clone());
    let (_, cx) = cx.add_window_view(|_, _| host);
    cx.update(|window, cx| window.focus_next(cx));
    press(cx);
    assert_eq!(count.get(), 0);
    press(cx);
    assert_eq!(count.get(), 1);

    press(cx);
    cx.executor().advance_clock(ARMED_FOR);
    cx.run_until_parked();
    press(cx);
    assert_eq!(count.get(), 1, "the first click expired");
}
