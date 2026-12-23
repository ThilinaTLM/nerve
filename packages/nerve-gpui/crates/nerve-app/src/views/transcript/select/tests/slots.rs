use gpui::TestAppContext;
use nerve_ui::selection::{Host, RowScope, set_current_row};

use super::*;

#[gpui::test]
fn slots_follow_the_order_on_screen(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert_eq!(take(1, cx), None, "outside a row");
        let host = Host::new();
        set_current_row(cx, Some(RowScope { host, row: 0 }));
        let (view, body, error) = card(cx, |cx| {
            // A card builds its result view before the sections above it.
            let view = below(1, cx, || take(1, cx)).unwrap();
            let body = take(2, cx).unwrap();
            (view, body, below(2, cx, || take(1, cx)).unwrap())
        });
        assert!(body < view && view < error);
        // Opening a member of a fold leaves the slots of the next one alone.
        let second = |cx: &mut App| member(1, cx, |cx| take(1, cx));
        let before = second(cx);
        member(0, cx, |cx| take(40, cx));
        assert_eq!(second(cx), before);
        assert_eq!(none(cx, |cx| take(1, cx)), None);
        assert_eq!(take(1, cx), None, "outside a card");
    });
}
