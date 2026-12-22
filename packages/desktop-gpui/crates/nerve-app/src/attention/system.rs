//! System notifications, one per tag: a newer one replaces the older, and it
//! can be withdrawn. Titles and bodies can hold private content, so they are
//! never logged.
//!
//! Linux talks to the notification service over D-Bus (GPUI's call can neither
//! replace nor withdraw); elsewhere GPUI's API is used.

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

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub use portable::Notifier;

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
                log::warn!("system notifications: {e}");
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
                log::debug!("closing a system notification: {e}");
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
        loop {
            let command = match &mut session {
                // Signals first: they are about what was shown before.
                Some(open) => match select(open.signals.next(), commands.next()).await {
                    Either::Left((Some(Ok(signal)), _)) => {
                        open.signal(&signal, &responses);
                        continue;
                    }
                    // The connection dropped; the next one to show reconnects.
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
                        if session.is_none() {
                            session = Some(Session::connect().await?);
                        }
                        match &mut session {
                            Some(open) => open.show(&notification).await,
                            None => Ok(()),
                        }
                    };
                    if let Err(e) = shown.await {
                        log::warn!("showing a system notification: {e}");
                        let _ = responses.unbounded_send(Response::Failed(notification.tag));
                    }
                }
                Some(Command::Withdraw(tag)) => {
                    if let Some(open) = &mut session {
                        open.withdraw(&tag).await;
                    }
                }
                None => return,
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
mod portable {
    use futures::channel::mpsc;
    use gpui::{App, SystemNotification};

    use super::{Notification, Response};

    pub struct Notifier;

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
    }
}

/// Where responses of a [`Notifier`] arrive.
pub type Responses = mpsc::UnboundedReceiver<Response>;

#[cfg(all(test, any(target_os = "linux", target_os = "freebsd")))]
#[path = "tests/system.rs"]
mod tests;
