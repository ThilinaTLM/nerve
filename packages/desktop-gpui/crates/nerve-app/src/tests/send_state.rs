use gpui::{AppContext as _, TestAppContext};

use super::*;

#[gpui::test]
fn an_error_stays_with_its_conversation(cx: &mut TestAppContext) {
    let state = cx.new(|_| SendState::default());
    state.update(cx, |s, cx| {
        s.set_error("conv_1", "Could not compact: busy".into(), cx);
        assert_eq!(s.error("conv_1"), Some("Could not compact: busy"));
        assert_eq!(s.error("conv_2"), None);

        // Another conversation's send leaves it; its own clears it.
        s.start_sending("conv_2", cx);
        assert!(s.error("conv_1").is_some());
        s.start_sending("conv_1", cx);
        assert_eq!(s.error("conv_1"), None);
    });
}
