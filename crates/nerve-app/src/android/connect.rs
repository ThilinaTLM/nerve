//! The page that asks for a Nerve server and pairs with it, and that connects
//! to a known one.

use gpui::{Context, Entity, FontWeight, SharedString, Subscription, Window, prelude::*, rems};
use nerve_client::releases::{is_newer, latest_release, release_apk, release_page};
use nerve_client::{VERSION, WrongVersion, connect_remote};
use nerve_ui::phone;
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_SANS;

use super::{Host, Scan, remember, show_workspace};
use crate::pairing_link;
use crate::views::phone::nav_card;

enum Problem {
    Failed(SharedString),
    /// The server accepted this phone, but is of this other version.
    WrongVersion(String),
}

enum State {
    Asking { problem: Option<Problem> },
    Connecting { origin: SharedString },
}

pub struct ConnectPage {
    address: Entity<TextArea>,
    code: Entity<TextArea>,
    state: State,
    /// The latest stable release, once GitHub told.
    latest: Option<String>,
    _subscriptions: [Subscription; 2],
}

impl ConnectPage {
    /// Connects to `origin` at once when it is given.
    pub fn new(origin: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        phone::set_touch_sizes(true);
        window.set_rem_size(gpui::px(17.));
        let address = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Address or pairing link")
                .single_line(true)
        });
        let code = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Only for a new server")
                .single_line(true)
        });
        let submit = |this: &mut Self,
                      _: &Entity<TextArea>,
                      event: &TextAreaEvent,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
            if matches!(event, TextAreaEvent::Submit) {
                this.submit(window, cx);
            }
        };
        let subscriptions = [
            cx.subscribe_in(&address, window, submit),
            cx.subscribe_in(&code, window, submit),
        ];
        let mut this = Self {
            address,
            code,
            state: State::Asking { problem: None },
            latest: None,
            _subscriptions: subscriptions,
        };
        if let Some(origin) = origin {
            this.address
                .update(cx, |input, cx| input.set_text(origin.clone(), cx));
            this.connect(origin, None, window, cx);
        } else {
            this.look_for_update(cx);
        }
        this
    }

    /// Asks again, and tells what went wrong.
    fn fail(&mut self, problem: Problem, cx: &mut Context<Self>) {
        self.state = State::Asking {
            problem: Some(problem),
        };
        self.look_for_update(cx);
        cx.notify();
    }

    /// Without an answer, such as offline, the page offers no update.
    fn look_for_update(&self, cx: &mut Context<Self>) {
        if self.latest.is_some() {
            return;
        }
        let latest = cx.background_spawn(async { latest_release() });
        cx.spawn(async move |this, cx| match latest.await {
            Ok(version) => {
                let _ = this.update(cx, |this, cx| {
                    this.latest = Some(version);
                    cx.notify();
                });
            }
            Err(e) => tracing::info!("looking for an update: {e:#}"),
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, State::Connecting { .. }) {
            return;
        }
        let Some((origin, linked)) = pairing_link::parse(self.address.read(cx).text()) else {
            let error = "Enter the address of a Nerve server.";
            return self.fail(Problem::Failed(error.into()), cx);
        };
        let typed = self.code.read(cx).text().trim().to_string();
        let code = Some(typed).filter(|code| !code.is_empty()).or(linked);
        self.connect(origin, code, window, cx);
    }

    fn scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scanned = (cx.global::<Host>().scan)();
        cx.spawn_in(window, async move |this, cx| {
            let scan = scanned.await.unwrap_or(Scan::Cancelled);
            let _ = this.update_in(cx, |this, window, cx| {
                let error = match scan {
                    Scan::Code(text) => match pairing_link::parse_scanned(&text) {
                        Some((origin, code)) => {
                            return this.connect(origin, Some(code), window, cx);
                        }
                        None => "This is not a Nerve pairing code.",
                    },
                    Scan::NoCamera => "Allow the camera for Nerve in Android's settings to scan.",
                    Scan::Cancelled => return,
                };
                this.fail(Problem::Failed(error.into()), cx);
            });
        })
        .detach();
    }

    fn connect(
        &mut self,
        origin: String,
        code: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.dismiss_virtual_keyboard();
        self.state = State::Connecting {
            origin: origin.clone().into(),
        };
        cx.notify();
        let host = cx.global::<Host>();
        let (name, store) = (host.device_name.clone(), host.credentials.clone());
        let unpaired = code.is_none() && store.load(&origin).is_none();
        let server = origin.clone();
        let connected =
            cx.background_spawn(
                async move { connect_remote(&server, code.as_deref(), &name, store) },
            );
        cx.spawn_in(window, async move |this, cx| {
            let result = connected.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(target) => window.defer(cx, move |window, cx| {
                    show_workspace(origin, target, window, cx);
                }),
                Err(e) => {
                    tracing::warn!("connecting to {origin}: {e:#}");
                    let problem = match e.downcast::<WrongVersion>() {
                        Ok(wrong) => {
                            // The updated app then connects by itself.
                            remember(&origin, cx);
                            Problem::WrongVersion(wrong.server)
                        }
                        Err(_) if unpaired => Problem::Failed(
                            "This phone is not paired with the server. Use a code from \
                             Settings \u{2192} Remote access."
                                .into(),
                        ),
                        Err(e) => Problem::Failed(format!("{e:#}").into()),
                    };
                    this.fail(problem, cx);
                }
            });
        })
        .detach();
    }

    /// What went wrong. For a newer server, also its version of this app.
    fn notice(problem: &Problem, latest: Option<&str>) -> impl IntoElement {
        let (text, download) = match problem {
            Problem::Failed(text) => (text.clone(), None),
            Problem::WrongVersion(server) if is_newer(server, VERSION) => {
                let prerelease = latest.is_some_and(|latest| is_newer(server, latest));
                let kind = if prerelease { ", a pre-release" } else { "" };
                let text = format!(
                    "The server runs Nerve {server}{kind}, but this app is {VERSION}. Install \
                     the same version to connect."
                );
                let download = link(
                    "connect-matching",
                    format!("Download Nerve {server}"),
                    IconName::Download,
                    release_apk(server),
                );
                (text.into(), Some(download))
            }
            // Android does not install an older app over a newer one.
            Problem::WrongVersion(server) => {
                let text = format!(
                    "The server runs Nerve {server}, but this app is {VERSION}. Update Nerve on \
                     the server to connect."
                );
                (text.into(), None)
            }
        };
        v_flex()
            .gap_2()
            .child(Label::new(text).color(Tone::Destructive))
            .children(download)
    }

    /// Offers the latest stable release. Not next to a wrong version, where
    /// only the server's own helps.
    fn update(&self, problem: Option<&Problem>) -> Option<impl IntoElement> {
        if matches!(problem, Some(Problem::WrongVersion(_))) {
            return None;
        }
        let latest = self.latest.as_deref().filter(|v| is_newer(v, VERSION))?;
        let text = format!("Nerve {latest} is available. This app is {VERSION}.");
        let page = release_page(latest);
        Some(
            v_flex()
                .gap_2()
                .child(Label::new(text).color(TextColor::Muted))
                .child(link(
                    "connect-update",
                    "View release",
                    IconName::ExternalLink,
                    page,
                )),
        )
    }
}

/// A button that opens a web page.
fn link(
    id: &'static str,
    label: impl Into<SharedString>,
    icon: IconName,
    url: String,
) -> impl IntoElement {
    h_flex().child(
        Button::new(id, label)
            .icon(icon)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Large)
            .on_click(move |_, _, cx| (cx.global::<Host>().open_url)(&url)),
    )
}

impl Render for ConnectPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let visible = phone::visible(window);
        let size = window.viewport_size();
        let (connecting, problem) = match &self.state {
            State::Asking { problem } => (None, problem.as_ref()),
            State::Connecting { origin } => (Some(origin.clone()), None),
        };
        // Someone who only looked at this page returns to their server here.
        let known: Vec<_> = crate::servers::known(cx)
            .into_iter()
            .map(|server| {
                let origin = server.origin.clone();
                nav_card(
                    format!("connect-{origin}"),
                    Icon::new(IconName::Server)
                        .color(TextColor::Muted)
                        .into_any_element(),
                    server.name().into(),
                    Some("Paired".into()),
                    cx,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.connect(origin.clone(), None, window, cx)
                }))
            })
            .collect();
        let body = match connecting {
            Some(origin) => h_flex()
                .gap_2()
                .child(Spinner::new().size(IconSize::Small).color(TextColor::Muted))
                .child(Label::new(format!("Connecting to {}", crate::servers::name(&origin))).color(TextColor::Muted))
                .into_any_element(),
            None => v_flex()
                .w_full()
                .gap_4()
                .child(
                    Label::new(
                        "In Nerve on your computer, open Settings \u{2192} Remote access and scan the code.",
                    )
                    .color(TextColor::Muted),
                )
                .child(
                    h_flex().child(
                    Button::new("connect-scan", "Scan QR code")
                        .icon(IconName::ScanQrCode)
                        .style(ButtonStyle::Solid)
                        .size(ControlSize::Large)
                        .on_click(cx.listener(|this, _, window, cx| this.scan(window, cx))),
                    ),
                )
                .children(problem.map(|problem| Self::notice(problem, self.latest.as_deref())))
                .child(Label::new("Or enter it yourself").color(TextColor::Muted))
                .child(TextInput::new(&self.address).label("Server address"))
                .child(TextInput::new(&self.code).label("Pairing code"))
                .child(
                    h_flex().child(
                        Button::new("connect", "Connect")
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Large)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
                )
                .children(known)
                .children(self.update(problem))
                .into_any_element(),
        };
        v_flex()
            .id("connect-page")
            .size_full()
            .overflow_y_scroll()
            .pt(visible.top())
            .pb(size.height - visible.bottom())
            .px_6()
            .justify_center()
            .gap_6()
            .font_family(FONT_SANS)
            .bg(c.surface.editor)
            .text_color(c.text.default)
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        Icon::new(IconName::NerveMark)
                            .size(IconSize::Large)
                            .color(TextColor::Default),
                    )
                    .child(
                        Label::new("Connect to Nerve")
                            .role(TextRole::Heading)
                            .weight(FontWeight::MEDIUM),
                    ),
            )
            .child(gpui::div().w_full().max_w(rems(26.)).child(body))
    }
}
