use futures::channel::mpsc::unbounded;
use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn a_tab_loads_when_it_is_first_shown(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join("nerve-gpui-no-daemon");
    let hub = cx.new(|cx| {
        let (_, conversations) = unbounded();
        let (_, workbench) = unbounded();
        Hub::with_channels(
            DaemonTarget::new(home),
            None,
            (Client::offline(), conversations),
            (Client::offline(), workbench),
            cx,
        )
    });
    let requested = |cx: &mut TestAppContext, id: &str| {
        hub.read_with(cx, |hub, cx| {
            let conversation = hub.conversation(id, cx).expect("an open tab is tracked");
            conversation.read(cx).is_requested()
        })
    };
    hub.update(cx, |hub, cx| {
        hub.index.update(cx, |index, cx| index.select("proj_1", cx));
        hub.update_tabs(cx, |tabs| {
            tabs.select_project("proj_1");
            tabs.open_conversation("conv_a");
            tabs.open_conversation("conv_b");
        });
        hub.show_session(cx);
    });
    cx.run_until_parked();
    assert!(requested(cx, "conv_b"));
    assert!(!requested(cx, "conv_a"));

    hub.update(cx, |hub, cx| {
        hub.activate_tab(&TabKey::Conversation("conv_a".into()), cx)
    });
    cx.run_until_parked();
    assert!(requested(cx, "conv_a"));
}
