use futures::channel::mpsc::unbounded;
use gpui::{AppContext as _, TestAppContext};
use nerve_client::{Client, DaemonTarget};
use nerve_ui::platform::Platform;
use nerve_ui::{Theme, ThemeId};

use crate::hub::Hub;
use crate::shell::workspace::Workspace;

#[gpui::test]
fn closing_the_window_keeps_it_on_macos_only(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let hub = cx.new(|cx| {
            Hub::with_channels(
                DaemonTarget::new(std::env::temp_dir().join("nerve-gpui-no-daemon")),
                None,
                (Client::offline(), unbounded().1),
                (Client::offline(), unbounded().1),
                cx,
            )
        });
        Workspace::new(hub, window, cx)
    });
    cx.run_until_parked();
    assert!(!Platform::Mac.simulate(|| cx.simulate_close()));
    for platform in [Platform::Linux, Platform::Windows] {
        assert!(platform.simulate(|| cx.simulate_close()), "{platform:?}");
    }
}
