use gpui::{Context, Modifiers, Render, TestAppContext, size};

use super::*;
use crate::components::{ContextMenu, MenuEntry};

struct Owner {
    open: bool,
    chosen: usize,
}

impl Render for Owner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        settle_sheets(window);
        let (choose, close) = (cx.weak_entity(), cx.weak_entity());
        div().size_full().when(self.open, |el| {
            let entry = MenuEntry::item("Copy", move |_, cx| {
                choose.update(cx, |this, _| this.chosen += 1).unwrap();
            });
            // As the owners of a menu place it.
            let menu = ContextMenu::new("menu", vec![entry]).on_dismiss(move |_, cx| {
                close
                    .update(cx, |this, cx| {
                        this.open = false;
                        cx.notify();
                    })
                    .unwrap();
            });
            el.child(deferred(
                anchored()
                    .position(point(px(120.), px(300.)))
                    .snap_to_window()
                    .child(div().child(menu)),
            ))
        })
    }
}

/// The test window has no frame clock, so draw the frame [`settle_sheets`]
/// asks for.
fn settle(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn a_menu_is_a_sheet_on_a_phone(cx: &mut TestAppContext) {
    cx.update(|cx| crate::theme::set_theme(crate::theme::ThemeId::ALL[0], cx));
    let (owner, cx) = cx.add_window_view(|_, _| Owner {
        open: true,
        chosen: 0,
    });
    cx.simulate_resize(size(px(1000.), px(800.)));
    settle(cx);
    assert_eq!(sheets(), 0);
    cx.simulate_resize(size(px(390.), px(800.)));
    settle(cx);
    assert_eq!(sheets(), 1);

    // Its row is at the bottom of the window, whatever was pressed.
    cx.simulate_click(point(px(60.), px(775.)), Modifiers::default());
    settle(cx);
    owner.read_with(cx, |o, _| assert_eq!((o.chosen, o.open), (1, false)));
    assert_eq!(sheets(), 0);

    let show = |cx: &mut gpui::VisualTestContext| {
        owner.update(cx, |o, cx| {
            o.open = true;
            cx.notify();
        });
        settle(cx);
        assert_eq!(sheets(), 1);
    };
    show(cx);
    cx.simulate_click(point(px(60.), px(100.)), Modifiers::default());
    settle(cx);
    owner.read_with(cx, |o, _| assert_eq!((o.chosen, o.open), (1, false)));

    show(cx);
    cx.update(|window, cx| close_sheets(1, window, cx));
    settle(cx);
    assert_eq!(sheets(), 0);
}
