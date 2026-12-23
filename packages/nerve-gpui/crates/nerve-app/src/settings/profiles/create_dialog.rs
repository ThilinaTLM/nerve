//! Names a new or duplicated profile before it is created (the web's
//! `ProfileCreateDialog`): the label, and the ID agents refer to it by. The ID
//! follows the label until it is typed in, and cannot change afterwards.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, Styled, WeakEntity, Window, div,
};
use nerve_ui::components::{DialogShell, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::changes::{duplicate_name, id_from_label, id_problem, normalize_name};
use super::page::ProfilesPage;
use crate::settings::layered::Layer;
use crate::settings::page::PageEvent;

struct Plan {
    title: &'static str,
    description: String,
    submit: &'static str,
    label: String,
    /// The suggested ID when the label has no usable characters.
    fallback: String,
    layer: Layer,
    /// What the new file holds besides its name and label.
    definition: Value,
    taken: Vec<String>,
}

struct CreateDialog {
    page: WeakEntity<ProfilesPage>,
    focus: FocusHandle,
    plan: Plan,
    label: Entity<TextArea>,
    id: Entity<TextArea>,
    busy: bool,
    error: Option<String>,
}

impl Focusable for CreateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProfilesPage {
    fn level_name(&self, layer: Layer, cx: &App) -> String {
        match layer {
            Layer::User => "your user settings".to_string(),
            Layer::Project => {
                let project = self.documents.read(cx).project_name(cx);
                format!(
                    "the {} project",
                    project.as_ref().map_or("project", |name| name.as_ref())
                )
            }
        }
    }

    /// "New profile": a blank profile of the page's kind in `layer`.
    pub(super) fn new_profile(
        &mut self,
        layer: Layer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plan = Plan {
            title: "New profile",
            description: format!("A new profile in {}.", self.level_name(layer, cx)),
            submit: "Create",
            label: "New profile".to_string(),
            fallback: "new-profile".to_string(),
            layer,
            definition: json!({
                "schemaVersion": 1,
                "whenToUse": "Describe when to use this profile.",
                "instructions": "",
                "usableBy": self.kind.key(),
            }),
            taken: self.taken(),
        };
        open(plan, window, cx);
    }

    /// A copy under a new ID, in the profile's own layer (built-in ones go to
    /// User).
    pub(super) fn duplicate(&mut self, item: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row_of(item) else {
            return;
        };
        let Some(definition) = row.definition().cloned() else {
            return;
        };
        let layer = if row.origin == super::catalog::Origin::Project {
            Layer::Project
        } else {
            Layer::User
        };
        let plan = Plan {
            title: "Duplicate profile",
            description: format!(
                "A copy of {} in {}.",
                row.label(),
                self.level_name(layer, cx)
            ),
            submit: "Duplicate",
            label: format!("{} copy", row.label()),
            fallback: duplicate_name(&row.entry.name),
            layer,
            definition,
            taken: self.taken(),
        };
        open(plan, window, cx);
    }
}

fn open(plan: Plan, window: &mut Window, cx: &mut Context<ProfilesPage>) {
    let page = cx.weak_entity();
    let view = cx.new(|cx: &mut Context<CreateDialog>| {
        let mut field = |name: &'static str| {
            cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .accessible_name(name)
                    .tab_stop()
            })
        };
        let (label, id) = (field("Label"), field("ID"));
        label.update(cx, |input, cx| input.set_text(plan.label.clone(), cx));
        cx.observe(&label, |this: &mut CreateDialog, _, cx| {
            this.suggest(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&id, |this: &mut CreateDialog, _, cx| {
            this.normalize(cx);
            cx.notify();
        })
        .detach();
        let mut this = CreateDialog {
            page,
            focus: cx.focus_handle(),
            plan,
            label,
            id,
            busy: false,
            error: None,
        };
        this.suggest(cx);
        this
    });
    for input in [view.read(cx).label.clone(), view.read(cx).id.clone()] {
        let target = view.clone();
        window
            .subscribe(&input, cx, move |_, event: &TextAreaEvent, window, cx| {
                if matches!(event, TextAreaEvent::Submit) {
                    target.update(cx, |this, cx| this.submit(window, cx));
                }
            })
            .detach();
    }
    ModalLayer::open(
        view.clone(),
        ModalOptions {
            keep_on_outside_click: true,
            on_close: None,
        },
        window,
        cx,
    );
    let focus = view.read(cx).label.focus_handle(cx);
    window.focus(&focus, cx);
}

impl CreateDialog {
    fn suggested(&self, cx: &App) -> String {
        id_from_label(
            self.label.read(cx).text(),
            &self.plan.fallback,
            &self.plan.taken,
        )
    }

    /// Shows the suggested ID in the empty ID field.
    fn suggest(&mut self, cx: &mut Context<Self>) {
        let suggested = self.suggested(cx);
        self.id
            .update(cx, |input, cx| input.set_placeholder(suggested, cx));
    }

    fn normalize(&mut self, cx: &mut Context<Self>) {
        let typed = self.id.read(cx).text().to_string();
        let normal = normalize_name(&typed);
        if typed != normal {
            self.id.update(cx, |input, cx| input.set_text(normal, cx));
        }
    }

    fn effective_id(&self, cx: &App) -> String {
        let typed = self.id.read(cx).text().trim();
        if typed.is_empty() {
            self.suggested(cx)
        } else {
            typed.to_string()
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.effective_id(cx);
        if self.busy || id_problem(&name, &self.plan.taken).is_some() {
            return;
        }
        let label = self.label.read(cx).text().trim().to_string();
        let mut definition = self.plan.definition.clone();
        definition["name"] = name.clone().into();
        definition["label"] = if label.is_empty() { name } else { label }.into();
        let layer = self.plan.layer;
        let Ok(create) = self
            .page
            .update(cx, |page, cx| page.create_file(layer, definition, cx))
        else {
            return;
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = create.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(item) => {
                        ModalLayer::close(window, cx);
                        let _ = this.page.update(cx, |_, cx| cx.emit(PageEvent::Open(item)));
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for CreateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let danger = cx.theme().status(Tone::Destructive).fg;
        let problem = id_problem(&self.effective_id(cx), &self.plan.taken);
        let note = match &problem {
            Some(problem) => div().text_color(danger).child(problem.clone()),
            None => div()
                .text_color(muted)
                .child("Agents use this ID to refer to the profile. It cannot be changed later."),
        };
        let body = v_flex()
            .gap_3()
            .child(
                v_flex()
                    .gap_1p5()
                    .child("Label")
                    .child(TextInput::new(&self.label)),
            )
            .child(
                v_flex()
                    .gap_1p5()
                    .child("ID")
                    .child(TextInput::new(&self.id))
                    .child(note),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(danger).child(error)),
            );
        let this = cx.weak_entity();
        DialogShell::new("profile-create-dialog", &self.focus, self.plan.title)
            .description(self.plan.description.clone())
            .child(body)
            .footer(
                Button::new("profile-create-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("profile-create-submit", self.plan.submit)
                    .style(ButtonStyle::Solid)
                    .disabled(self.busy || problem.is_some())
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.submit(window, cx));
                    }),
            )
    }
}
