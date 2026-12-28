//! What the desktop shows outside the window. System notifications, one per
//! tag: a newer one replaces the older, and it can be withdrawn. Titles and
//! bodies can hold private content, so they are never logged. And the count on
//! the app icon.
//!
//! Linux talks D-Bus (GPUI's call can neither replace nor withdraw a
//! notification, and it has no count); a browser has its own API
//! (`browser/notifications.rs`), and so has Android (`android/notifications.rs`);
//! elsewhere GPUI's is used, with the count on
//! the Dock icon on macOS and none on Windows.

use futures::channel::mpsc;

#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
#[derive(Debug)]
pub struct Notification {
    pub tag: String,
    pub title: String,
    pub body: String,
    /// Waits for the user (an input request or a failure).
    pub urgent: bool,
}

/// What became of a posted notification, by tag.
#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub enum Response {
    Clicked(String),
    /// The notification service could not show it.
    Failed(String),
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use linux::Notifier;

#[cfg(target_os = "android")]
pub use crate::android::notifications::Notifier;

#[cfg(not(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "android",
    target_family = "wasm"
)))]
pub use portable::Notifier;

#[cfg(target_family = "wasm")]
pub use crate::browser::notifications::Notifier;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux {
    use std::collections::HashMap;
    use std::time::Duration;

    use futures::StreamExt as _;
    use futures::channel::mpsc;
    use futures::future::{Either, select};
    use zbus::Variant;
    use zbus::{Connection, MatchRule, Message, MessageStream};

    use super::{Notification, Response};
    use crate::desktop_identity::APP_ID;

    const SERVICE: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    /// The action key of a click on the notification itself.
    const DEFAULT_ACTION: &str = "default";

    enum Command {
        Show(Notification),
        Withdraw(String),
        /// The count on the app icon.
        Count(u32),
        /// Clears the count and ends the thread; the answer says it is sent.
        Close(std::sync::mpsc::Sender<()>),
    }

    pub struct Notifier {
        commands: mpsc::UnboundedSender<Command>,
    }

    impl Notifier {
        /// The thread talks to the session bus off the UI thread.
        pub fn new(responses: mpsc::UnboundedSender<Response>, _: &mut gpui::App) -> Self {
            let (commands, received) = mpsc::unbounded();
            let spawned = std::thread::Builder::new()
                .name("system-notifications".to_string())
                .spawn(move || futures::executor::block_on(run(received, responses)));
            if let Err(e) = spawned {
                tracing::warn!("system notifications: {e}");
            }
            Self { commands }
        }

        pub fn show(&mut self, notification: Notification, _: &mut gpui::App) {
            let _ = self.commands.unbounded_send(Command::Show(notification));
        }

        pub fn withdraw(&mut self, tag: &str, _: &mut gpui::App) {
            let _ = self
                .commands
                .unbounded_send(Command::Withdraw(tag.to_string()));
        }

        pub fn count(&mut self, count: u32, _: &mut gpui::App) {
            let _ = self.commands.unbounded_send(Command::Count(count));
        }

        /// Takes the count off the app icon before the process ends, waiting
        /// briefly for the bus.
        pub fn close(&mut self) {
            let (sent, done) = std::sync::mpsc::channel();
            if self.commands.unbounded_send(Command::Close(sent)).is_ok() {
                let _ = done.recv_timeout(Duration::from_millis(500));
            }
        }
    }

    impl Drop for Notifier {
        fn drop(&mut self) {
            self.close();
        }
    }

    /// The server's notifications by tag. An id means something only to the
    /// server that gave it (its unique bus name): a restarted one counts anew.
    #[derive(Default)]
    pub(super) struct Ids(HashMap<String, (String, u32)>);

    impl Ids {
        pub(super) fn insert(&mut self, tag: String, server: &str, id: u32) {
            self.0.insert(tag, (server.to_string(), id));
        }

        /// Forgets `tag`, returning its server and id.
        pub(super) fn take(&mut self, tag: &str) -> Option<(String, u32)> {
            self.0.remove(tag)
        }

        pub(super) fn tag(&self, server: &str, id: u32) -> Option<&str> {
            let found = self.0.iter().find(|(_, (s, i))| s == server && *i == id);
            found.map(|(tag, _)| tag.as_str())
        }
    }

    /// One bus connection and the signals of the notification service on it.
    struct Session {
        connection: Connection,
        /// One stream from before the first `Notify`, so no signal is missed.
        signals: MessageStream,
        ids: Ids,
    }

    impl Session {
        async fn connect() -> zbus::Result<Self> {
            let connection = zbus::connection::Builder::session()
                .method_timeout(Duration::from_secs(25))
                .build()
                .await?;
            let rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(SERVICE)
                .path(PATH)
                .build()?;
            // Room for what arrives while a method call is awaited.
            let signals = MessageStream::for_match_rule(rule, &connection, 256.try_into().ok());
            Ok(Self {
                signals: signals.await?,
                connection,
                ids: Ids::default(),
            })
        }

        /// The `Unity.LauncherEntry` signal docks and task bars read.
        async fn count(&self, count: u32) -> zbus::Result<()> {
            let properties = HashMap::from([
                ("count", Variant::from(i64::from(count))),
                ("count-visible", Variant::from(count > 0)),
            ]);
            self.connection
                .emit_signal(
                    None::<&str>,
                    "/dev/nerve/gpui/LauncherEntry",
                    "com.canonical.Unity.LauncherEntry",
                    "Update",
                    &(format!("application://{APP_ID}.desktop"), properties),
                )
                .await
        }

        async fn call<B>(&self, to: &str, method: &str, body: &B) -> zbus::Result<Message>
        where
            B: serde::Serialize + zbus::wire::DynamicType,
        {
            self.connection
                .call_method(Some(to), PATH, Some(SERVICE), method, body)
                .await
        }

        async fn show(&mut self, notification: &Notification) -> zbus::Result<()> {
            // Also starts the service and tells which one is running now.
            let reply = self.call(SERVICE, "GetCapabilities", &()).await?;
            let server = sender(&reply);
            let markup = reply
                .body()
                .deserialize::<Vec<String>>()?
                .iter()
                .any(|c| c == "body-markup");
            let body = if markup {
                escape(&notification.body)
            } else {
                notification.body.clone()
            };
            let replaces = match self.ids.take(&notification.tag) {
                Some((of, id)) if of == server => id,
                _ => 0,
            };
            let urgency: u8 = if notification.urgent { 2 } else { 1 };
            let hints = HashMap::from([
                ("urgency", Variant::from(urgency)),
                ("desktop-entry", Variant::from(APP_ID)),
                // The app plays its own tone.
                ("suppress-sound", Variant::from(true)),
            ]);
            let arguments = (
                "Nerve",
                replaces,
                APP_ID,
                &notification.title,
                body,
                [DEFAULT_ACTION, "Open"].as_slice(),
                hints,
                -1i32,
            );
            let reply = self.call(SERVICE, "Notify", &arguments).await?;
            let id = reply.body().deserialize()?;
            self.ids
                .insert(notification.tag.clone(), &sender(&reply), id);
            Ok(())
        }

        async fn withdraw(&mut self, tag: &str) {
            let Some((server, id)) = self.ids.take(tag) else {
                return;
            };
            // To that very server: a later one must not close its own `id`.
            if let Err(e) = self.call(&server, "CloseNotification", &id).await {
                tracing::debug!("closing a system notification: {e}");
            }
        }

        fn signal(&mut self, signal: &Message, responses: &mpsc::UnboundedSender<Response>) {
            let server = sender(signal);
            let header = signal.header();
            let body = signal.body();
            match header.member().map(|m| m.as_str()) {
                Some("ActionInvoked") => {
                    let Ok((id, action)) = body.deserialize::<(u32, String)>() else {
                        return;
                    };
                    if let Some(tag) = self.ids.tag(&server, id)
                        && action == DEFAULT_ACTION
                    {
                        let _ = responses.unbounded_send(Response::Clicked(tag.to_string()));
                    }
                }
                Some("NotificationClosed") => {
                    let Ok((id, _)) = body.deserialize::<(u32, u32)>() else {
                        return;
                    };
                    if let Some(tag) = self.ids.tag(&server, id).map(str::to_string) {
                        self.ids.take(&tag);
                    }
                }
                _ => {}
            }
        }
    }

    fn sender(message: &Message) -> String {
        let header = message.header();
        header.sender().map(|s| s.to_string()).unwrap_or_default()
    }

    /// Text for a server that reads the body as markup.
    fn escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    async fn run(
        mut commands: mpsc::UnboundedReceiver<Command>,
        responses: mpsc::UnboundedSender<Response>,
    ) {
        let mut session: Option<Session> = None;
        // What the app icon should show.
        let mut count = 0;
        loop {
            let command = match &mut session {
                // Signals first: they are about what was shown before.
                Some(open) => match select(open.signals.next(), commands.next()).await {
                    Either::Left((Some(Ok(signal)), _)) => {
                        open.signal(&signal, &responses);
                        continue;
                    }
                    // The connection dropped; the next thing to send
                    // reconnects.
                    Either::Left(_) => {
                        session = None;
                        continue;
                    }
                    Either::Right((command, _)) => command,
                },
                None => commands.next().await,
            };
            match command {
                Some(Command::Show(notification)) => {
                    let shown = async {
                        let open = connected(&mut session, count).await?;
                        open.show(&notification).await
                    };
                    if let Err(e) = shown.await {
                        tracing::warn!("showing a system notification: {e}");
                        let _ = responses.unbounded_send(Response::Failed(notification.tag));
                    }
                }
                Some(Command::Withdraw(tag)) => {
                    if let Some(open) = &mut session {
                        open.withdraw(&tag).await;
                    }
                }
                Some(Command::Count(next)) => {
                    count = next;
                    let sent = async {
                        match &session {
                            Some(open) => open.count(count).await,
                            // Connecting sends it.
                            None => connected(&mut session, count).await.map(|_| ()),
                        }
                    };
                    if let Err(e) = sent.await {
                        tracing::warn!("setting the app icon count: {e}");
                    }
                }
                Some(Command::Close(done)) => {
                    if count > 0
                        && let Some(open) = &session
                        && let Err(e) = open.count(0).await
                    {
                        tracing::warn!("clearing the app icon count: {e}");
                    }
                    let _ = done.send(());
                    return;
                }
                None => return,
            }
        }
    }

    /// The open session, connecting first if there is none. A new connection
    /// sends the current `count`: docks drop it with the old one.
    async fn connected(session: &mut Option<Session>, count: u32) -> zbus::Result<&mut Session> {
        let open = match session.take() {
            Some(open) => open,
            None => {
                let open = Session::connect().await?;
                if count > 0 {
                    open.count(count).await?;
                }
                open
            }
        };
        Ok(session.insert(open))
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "android",
    target_family = "wasm"
)))]
mod portable {
    use futures::channel::mpsc;
    use gpui::{App, SystemNotification};

    use super::{Notification, Response};

    pub struct Notifier;

    /// The count on the Dock icon.
    #[cfg(target_os = "macos")]
    fn set_badge(count: u32) {
        use objc2_app_kit::NSApplication;
        use objc2_foundation::{MainThreadMarker, NSString};

        let Some(thread) = MainThreadMarker::new() else {
            return;
        };
        let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
        NSApplication::sharedApplication(thread)
            .dockTile()
            .setBadgeLabel(label.as_deref());
    }

    /// Windows has no cheap way: its taskbar overlay needs the window handle
    /// and an icon per count.
    #[cfg(not(target_os = "macos"))]
    fn set_badge(_: u32) {}

    impl Notifier {
        pub fn new(responses: mpsc::UnboundedSender<Response>, cx: &mut App) -> Self {
            cx.on_system_notification_response(move |response, _| {
                let _ = responses.unbounded_send(Response::Clicked(response.tag.to_string()));
            });
            Self
        }

        pub fn show(&mut self, notification: Notification, cx: &mut App) {
            cx.show_system_notification(SystemNotification {
                tag: notification.tag.into(),
                title: notification.title.into(),
                body: notification.body.into(),
                actions: Vec::new(),
            });
        }

        pub fn withdraw(&mut self, tag: &str, cx: &mut App) {
            cx.dismiss_system_notification(tag).detach();
        }

        pub fn count(&mut self, count: u32, _: &mut App) {
            set_badge(count);
        }

        pub fn close(&mut self) {
            set_badge(0);
        }
    }
}

/// Where responses of a [`Notifier`] arrive.
pub type Responses = mpsc::UnboundedReceiver<Response>;

#[cfg(all(test, any(target_os = "linux", target_os = "freebsd")))]
#[path = "tests/system.rs"]
mod tests;
