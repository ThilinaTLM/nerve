//! The "unsaved changes" dialog of closing a file tab, several tabs or the
//! app. One modal lists the files; the default is Save and close.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, SharedString, Styled, Window, div,
};
use nerve_ui::components::{Button, ButtonStyle, DialogShell, DialogSize, ModalLayer};
use nerve_ui::prelude::*;

/// What the user decided; Cancel just closes the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardChoice {
    Save,
    Discard,
}

type Handler = Rc<dyn Fn(GuardChoice, &mut Window, &mut gpui::App)>;

pub struct GuardDialog {
    focus: FocusHandle,
    names: Vec<SharedString>,
    quitting: bool,
    on_choice: Handler,
}

impl GuardDialog {
    /// Opens the dialog for the files `names`. `quitting` words it for the
    /// app closing.
    pub fn open(
        names: Vec<SharedString>,
        quitting: bool,
        on_choice: impl Fn(GuardChoice, &mut Window, &mut gpui::App) + 'static,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> gpui::WeakEntity<Self> {
        let view = gpui::AppContext::new(cx, |cx| Self {
            focus: cx.focus_handle(),
            names,
            quitting,
            on_choice: Rc::new(on_choice),
        });
        let weak = view.downgrade();
        ModalLayer::open(view, Default::default(), window, cx);
        weak
    }
}

impl Focusable for GuardDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GuardDialog {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let many = self.names.len() > 1;
        let title: SharedString = if many {
            format!("Save changes to {} files?", self.names.len()).into()
        } else {
            format!("Save changes to {}?", self.names[0]).into()
        };
        let description = match (self.quitting, many) {
            (true, _) => "Nerve is closing. Unsaved changes will be lost if you don't save them.",
            (false, true) => "Your changes will be lost if you don't save them.",
            (false, false) => "Your changes will be lost if you don't save them.",
        };
        let choose = |choice: GuardChoice, handler: &Handler| {
            let handler = handler.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                ModalLayer::close(window, cx);
                handler(choice, window, cx);
            }
        };
        let (save_label, discard_label) = if many {
            ("Save all and close", "Discard all")
        } else {
            ("Save and close", "Discard changes")
        };
        let save = self.on_choice.clone();
        div()
            .min_w_0()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" {
                    ModalLayer::close(window, cx);
                    save(GuardChoice::Save, window, cx);
                }
            })
            .child(
                DialogShell::new("file-guard", &self.focus, title)
                    .size(DialogSize::Confirm)
                    .description(description)
                    .when(many, |d| {
                        d.child(
                            div().v_flex().gap_0p5().children(
                                self.names
                                    .iter()
                                    .map(|n| Label::new(n.clone()).color(TextColor::Muted)),
                            ),
                        )
                    })
                    .footer(
                        Button::new("guard-cancel", "Cancel")
                            .style(ButtonStyle::Outlined)
                            .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                    )
                    .footer(
                        Button::new("guard-discard", discard_label)
                            .style(ButtonStyle::Destructive)
                            .on_click(choose(GuardChoice::Discard, &self.on_choice)),
                    )
                    .footer(
                        Button::new("guard-save", save_label)
                            .style(ButtonStyle::Solid)
                            .on_click(choose(GuardChoice::Save, &self.on_choice)),
                    ),
            )
    }
}
