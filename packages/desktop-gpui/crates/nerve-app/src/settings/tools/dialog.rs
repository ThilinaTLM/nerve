//! "Configure <tool>" (the web's `ToolConfigDialog` and `ToolConfigForm`):
//! one layer's settings of a tool, saved as its whole payload.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, SharedString, Styled, Window,
};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, SegmentOption, SegmentedControl,
};
use nerve_ui::prelude::*;
use serde_json::Value;

use super::form::ToolForm;
use super::model::ToolRow;
use crate::settings::layered::Layer;

pub struct ToolDialogInput {
    pub tool: &'static ToolRow,
    /// A project is open: the dialog asks which layer the change applies to.
    pub layered: bool,
    pub locked: bool,
    pub user_locked: bool,
    /// The effective payload at User and in the project.
    pub user: Value,
    pub project: Value,
    /// (name, label) of the profiles a main agent can use.
    pub profiles: Vec<(String, String)>,
}

type OnSave = Rc<dyn Fn(Layer, Value, &mut App)>;

struct ToolDialog {
    focus: FocusHandle,
    input: ToolDialogInput,
    layer: Layer,
    form: Entity<ToolForm>,
    on_save: OnSave,
}

impl Focusable for ToolDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens the dialog; `on_save` gets the layer chosen and the new payload.
pub fn open(
    input: ToolDialogInput,
    on_save: impl Fn(Layer, Value, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx: &mut Context<ToolDialog>| {
        let form = cx.new(|cx| ToolForm::new(input.tool, input.profiles.clone(), cx));
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        // Opening is refused unless one of the layers can be written.
        let layer = if input.user_locked {
            Layer::Project
        } else {
            Layer::User
        };
        let mut this = ToolDialog {
            focus: cx.focus_handle(),
            input,
            layer,
            form,
            on_save: Rc::new(on_save),
        };
        this.load(layer, cx);
        this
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
    let focus = view.read(cx).focus.clone();
    window.focus(&focus, cx);
}

impl ToolDialog {
    /// Seeds the form with a layer's effective payload.
    fn load(&mut self, layer: Layer, cx: &mut Context<Self>) {
        self.layer = layer;
        let payload = match layer {
            Layer::User => self.input.user.clone(),
            Layer::Project => self.input.project.clone(),
        };
        self.form.update(cx, |form, cx| form.load(payload, cx));
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.form.read(cx);
        if !form.valid(cx) {
            return;
        }
        let (layer, payload, on_save) = (self.layer, form.payload(cx), self.on_save.clone());
        window.defer(cx, move |window, cx| {
            ModalLayer::close(window, cx);
            on_save(layer, payload, cx);
        });
    }
}

impl Render for ToolDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let layer = self.input.layered.then(|| {
            let this = cx.weak_entity();
            let control = SegmentedControl::new("tool-layer", "Applies to")
                .options([
                    SegmentOption::new("user", "User").disabled(self.input.user_locked),
                    SegmentOption::new("project", "Project").disabled(self.input.locked),
                ])
                .selected(Some(match self.layer {
                    Layer::User => "user",
                    Layer::Project => "project",
                }))
                .on_select(move |value: &SharedString, _, cx| {
                    let layer = if value.as_ref() == "project" {
                        Layer::Project
                    } else {
                        Layer::User
                    };
                    let _ = this.update(cx, |this, cx| this.load(layer, cx));
                });
            h_flex()
                .gap_2()
                .text_color(muted)
                .child("Applies to")
                .child(control)
        });
        let auto_detect = (self.input.tool.id == "python_exec").then(|| {
            let form = self.form.clone();
            Button::new("tool-auto-detect", "Use auto-detect")
                .style(ButtonStyle::Outlined)
                .on_click(move |_, _, cx| form.update(cx, |form, cx| form.auto_detect(cx)))
        });
        let this = cx.weak_entity();
        let body = v_flex().gap_4().children(layer).child(self.form.clone());
        let title = format!("Configure {}", self.input.tool.label);
        let mut shell = DialogShell::new("tool-config-dialog", &self.focus, title)
            .size(DialogSize::Default)
            .child(body);
        if !self.input.layered {
            shell = shell.description("Applies to every project unless it changes this.");
        }
        if let Some(button) = auto_detect {
            shell = shell.footer(button);
        }
        shell
            .footer(
                Button::new("tool-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("tool-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(!self.form.read(cx).valid(cx))
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.save(window, cx));
                    }),
            )
    }
}
