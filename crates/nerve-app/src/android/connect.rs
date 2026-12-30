//! The page that asks for a Nerve server and pairs with it, and that connects
//! to a known one.

use gpui::{Context, Entity, FontWeight, SharedString, Subscription, Window, prelude::*, rems};
use nerve_client::connect_remote;
use nerve_ui::phone;
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_SANS;

use super::{Host, Scan, show_workspace};
use crate::pairing_link;
use crate::views::phone::nav_card;

enum State {
    Asking { error: Option<SharedString> },
    Connecting { origin: SharedString },
}

pub struct ConnectPage {
    address: Entity<TextArea>,
    code: Entity<TextArea>,
    state: State,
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
            state: State::Asking { error: None },
            _subscriptions: subscriptions,
        };
        if let Some(origin) = origin {
            this.address
                .update(cx, |input, cx| input.set_text(origin.clone(), cx));
            this.connect(origin, None, window, cx);
        }
        this
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, State::Connecting { .. }) {
            return;
        }
        let Some((origin, linked)) = pairing_link::parse(self.address.read(cx).text()) else {
            self.state = State::Asking {
                error: Some("Enter the address of a Nerve server.".into()),
            };
            return cx.notify();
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
                this.state = State::Asking {
                    error: Some(error.into()),
                };
                cx.notify();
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
                    let error = match unpaired {
                        true => "This phone is not paired with the server. Use a code from \
                                 Settings \u{2192} Remote access."
                            .into(),
                        false => format!("{e:#}").into(),
                    };
                    this.state = State::Asking { error: Some(error) };
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for ConnectPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let visible = phone::visible(window);
        let size = window.viewport_size();
        let (connecting, error) = match &self.state {
            State::Asking { error } => (None, error.clone()),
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
                .children(error.map(|error| Label::new(error).color(Tone::Destructive)))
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
