//! "Sign in to {account}" (the web's `AccountSignInDialog`), for an account
//! the list already has.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, SharedString, Subscription, Window,
};
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;

use super::{ACCOUNT_DESCRIPTION, SignIn, SignInPanel};

pub struct SignInDialog {
    title: SharedString,
    panel: Entity<SignInPanel>,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl SignInDialog {
    /// `on_success` runs once the sign-in succeeded; the dialog stays until
    /// Done.
    pub fn open(
        name: &str,
        flow: Entity<SignIn>,
        on_success: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let title = format!("Sign in to {name}").into();
        let view = cx.new(|cx| {
            let mut told = false;
            let subscription = cx.observe(&flow, move |_, flow: Entity<SignIn>, cx| {
                if !told && flow.read(cx).succeeded() {
                    told = true;
                    on_success(cx);
                }
                cx.notify();
            });
            let panel = cx.new(|cx| SignInPanel::new(flow, cx));
            cx.observe(&panel, |_, _, cx| cx.notify()).detach();
            Self {
                title,
                panel,
                focus: cx.focus_handle(),
                _subscription: subscription,
            }
        });
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
    }
}

impl Focusable for SignInDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SignInDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let shell = DialogShell::new("sign-in", &self.focus, self.title.clone())
            .description(ACCOUNT_DESCRIPTION)
            .size(DialogSize::Small)
            .child(self.panel.clone());
        let panel = self.panel.read(cx);
        if panel.flow().read(cx).succeeded() {
            return shell.footer(
                Button::new("sign-in-done", "Done")
                    .style(ButtonStyle::Solid)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            );
        }
        let submit = panel.asks_text(cx).then(|| {
            let panel = self.panel.clone();
            Button::new("sign-in-submit", "Submit")
                .style(ButtonStyle::Solid)
                .disabled(!self.panel.read(cx).can_submit(false, cx))
                .on_click(move |_, _, cx| panel.update(cx, |panel, cx| panel.submit(cx)))
        });
        let shell = shell.footer(
            Button::new("sign-in-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        );
        match submit {
            Some(submit) => shell.footer(submit),
            None => shell,
        }
    }
}
