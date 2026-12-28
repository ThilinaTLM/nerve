use std::cell::RefCell;

use gpui::{Context, KeyUpEvent, Keystroke, Render, TestAppContext, VisualTestContext};

use super::*;
use crate::theme::{Theme, ThemeId};

type Log = Rc<RefCell<Vec<&'static str>>>;

struct Host {
    log: Log,
    disabled: bool,
    action_disabled: bool,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (action, bypass) = (self.log.clone(), self.log.clone());
        SplitButton::new("merge", "Merge", "Merge options")
            .disabled(self.disabled)
            .action_disabled(self.action_disabled)
            .on_click(move |_, _, _| action.borrow_mut().push("merge"))
            .menu(vec![MenuEntry::item("Bypass", move |_, _| {
                bypass.borrow_mut().push("bypass")
            })])
    }
}

/// Presses Enter on the first control Tab reaches, then on whatever has focus.
fn press_twice(
    disabled: bool,
    action_disabled: bool,
    cx: &mut TestAppContext,
) -> Vec<&'static str> {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let log = Log::default();
    let host = Host {
        log: log.clone(),
        disabled,
        action_disabled,
    };
    let (_, cx) = cx.add_window_view(|_, _| host);
    cx.update(|window, cx| window.focus_next(cx));
    press(cx);
    press(cx);
    log.take()
}

fn press(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_action_comes_first(cx: &mut TestAppContext) {
    assert_eq!(press_twice(false, false, cx), ["merge", "merge"]);
}

#[gpui::test]
fn the_menu_works_while_only_the_action_is_disabled(cx: &mut TestAppContext) {
    assert_eq!(press_twice(false, true, cx), ["bypass"]);
}

#[gpui::test]
fn disabled_covers_the_menu(cx: &mut TestAppContext) {
    assert!(press_twice(true, false, cx).is_empty());
}

#[gpui::test]
fn on_a_phone_the_menu_is_one_sheet(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let host = Host {
        log: Log::default(),
        disabled: false,
        action_disabled: true,
    };
    let (_, cx) = cx.add_window_view(|_, _| host);
    cx.simulate_resize(gpui::size(px(390.), px(800.)));
    cx.update(|window, cx| window.focus_next(cx));
    press(cx);
    assert_eq!(crate::phone::sheets(), 1);
}
