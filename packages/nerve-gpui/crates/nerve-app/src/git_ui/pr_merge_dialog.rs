//! The merge confirmation of a pull request (the web's
//! `PrMergeConfirmDialog.svelte`): Cancel, "Merge only" when the branch is
//! checked out locally, and the primary action that also runs the follow-up.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, SharedString,
    Window,
};
use nerve_client::contracts::GithubPrCore;
use nerve_ui::components::{
    Button, ButtonStyle, DialogShell, DialogSize, ModalLayer, ModalOptions,
};

use crate::github::merge::{CheckoutKind, FollowUp, Method, confirmation};

type Confirmed = Rc<dyn Fn(FollowUp, &mut Window, &mut App) + 'static>;

pub struct PrMergeDialog {
    focus: FocusHandle,
    title: SharedString,
    description: SharedString,
    confirm_label: SharedString,
    secondary_label: Option<SharedString>,
    destructive: bool,
    follow_up: FollowUp,
    on_confirm: Confirmed,
}

impl PrMergeDialog {
    /// Asks to merge `core` with `method`. `bypass` lists the unmet
    /// requirements the merge skips; `checkout` is where the head branch is
    /// checked out. `on_confirm` gets the chosen follow-up.
    pub fn open(
        core: &GithubPrCore,
        method: Option<Method>,
        bypass: Option<&str>,
        checkout: Option<CheckoutKind>,
        on_confirm: impl Fn(FollowUp, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let text = confirmation(core, method, bypass, checkout);
        let view = cx.new(|cx| PrMergeDialog {
            focus: cx.focus_handle(),
            title: text.title.into(),
            description: text.description.into(),
            confirm_label: text.confirm_label.into(),
            secondary_label: text.secondary_label.map(Into::into),
            destructive: text.destructive,
            follow_up: FollowUp::for_checkout(checkout),
            on_confirm: Rc::new(on_confirm),
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }
}

impl Focusable for PrMergeDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PrMergeDialog {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let primary = self.on_confirm.clone();
        let secondary = self.on_confirm.clone();
        let follow_up = self.follow_up;
        let mut dialog = DialogShell::new("pr-merge-dialog", &self.focus, self.title.clone())
            .size(DialogSize::Confirm)
            .description(self.description.clone())
            .footer(
                Button::new("pr-merge-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            );
        if let Some(label) = self.secondary_label.clone() {
            dialog = dialog.footer(
                Button::new("pr-merge-only", label)
                    .style(ButtonStyle::Outlined)
                    .on_click(move |_, window, cx| {
                        secondary(FollowUp::Stay, window, cx);
                        ModalLayer::close(window, cx);
                    }),
            );
        }
        dialog.footer(
            Button::new("pr-merge-confirm", self.confirm_label.clone())
                .style(if self.destructive {
                    ButtonStyle::Destructive
                } else {
                    ButtonStyle::Solid
                })
                .on_click(move |_, window, cx| {
                    primary(follow_up, window, cx);
                    ModalLayer::close(window, cx);
                }),
        )
    }
}
