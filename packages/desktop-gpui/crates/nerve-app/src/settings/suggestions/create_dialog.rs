//! "New prompt suggestion" (the web's `CreatePromptSuggestionDialog`).

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use nerve_ui::components::{
    Button, ButtonStyle, DialogShell, ModalLayer, ModalOptions, Select, TextInput,
};
use nerve_ui::prelude::*;

use super::model::Form;
use super::page::SuggestionsPage;
use crate::settings::api::Method;
use crate::settings::layered::Layer;

struct CreateDialog {
    page: gpui::WeakEntity<SuggestionsPage>,
    focus: FocusHandle,
    layer: Layer,
    /// The tab's project: its ID, name and directory.
    project: Option<(String, String, String)>,
    name: Entity<TextArea>,
    label: Entity<TextArea>,
    description: Entity<TextArea>,
    prompt: Entity<TextArea>,
    busy: bool,
    error: Option<String>,
}

impl Focusable for CreateDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SuggestionsPage {
    pub(super) fn new_suggestion(
        &mut self,
        layer: Layer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project(cx);
        let page = cx.weak_entity();
        let view = cx.new(|cx: &mut Context<CreateDialog>| {
            let mut field = |name: &'static str, placeholder: &'static str, single: bool| {
                let input = cx.new(|cx| {
                    TextArea::new(cx)
                        .single_line(single)
                        .placeholder(placeholder)
                        .accessible_name(name)
                        .tab_stop()
                });
                cx.observe(&input, |_, _, cx| cx.notify()).detach();
                input
            };
            CreateDialog {
                page,
                name: field("Name", "review-diff", true),
                label: field("Label", "Review diff", true),
                description: field(
                    "Description",
                    "Review current changes before committing.",
                    true,
                ),
                prompt: field(
                    "Prompt",
                    "Review the current diff for correctness risks and missing tests.",
                    false,
                ),
                focus: cx.focus_handle(),
                layer,
                project,
                busy: false,
                error: None,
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
        let focus = view.read(cx).name.focus_handle(cx);
        window.focus(&focus, cx);
    }
}

impl CreateDialog {
    fn form(&self, cx: &gpui::App) -> Form {
        let text = |input: &Entity<TextArea>| input.read(cx).text().to_string();
        Form {
            name: text(&self.name),
            label: text(&self.label),
            description: text(&self.description),
            prompt: text(&self.prompt),
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.project.as_ref().map(|p| p.0.as_str());
        let Some(params) = self.form(cx).params(self.layer, id) else {
            return;
        };
        if self.busy {
            return;
        }
        let Ok(api) = self.page.update(cx, |page, cx| page.api(cx)) else {
            return;
        };
        let reply = api.call(Method::SuggestionCreate, params);
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => {
                        ModalLayer::close(window, cx);
                        let _ = this.page.update(cx, |page, cx| page.load(cx).detach());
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
        let id = self.project.as_ref().map(|p| p.0.as_str());
        let form = self.form(cx);
        let complete = form.params(self.layer, id).is_some();
        let name = if form.name.is_empty() {
            "name".to_string()
        } else {
            form.name
        };
        let destination = match (&self.project, self.layer) {
            (Some((_, _, dir)), Layer::Project) => format!("{dir}/.nerve/suggestions/{name}.md"),
            _ => format!("~/.nerve/agent/suggestions/{name}.md"),
        };

        let mut scopes = vec![("user".into(), "User".into())];
        if self.project.is_some() {
            scopes.push(("project".into(), "Project".into()));
        }
        let this = cx.weak_entity();
        let mut scope = Select::new(
            "suggestion-scope",
            "Scope",
            scopes,
            if self.layer == Layer::Project {
                "project"
            } else {
                "user"
            },
        )
        .detail("user", "Available in every project")
        .full_width()
        .disabled(self.busy)
        .on_change(move |value: &gpui::SharedString, _, cx| {
            let layer = if value.as_ref() == "project" {
                Layer::Project
            } else {
                Layer::User
            };
            let _ = this.update(cx, |this, cx| {
                this.layer = layer;
                cx.notify();
            });
        });
        if let Some((_, project, _)) = &self.project {
            scope = scope.detail("project", format!("Only in {project}"));
        }

        let field = |label: &'static str| v_flex().gap_1p5().child(label);
        let body = v_flex()
            .gap_4()
            .child(field("Scope").child(scope))
            .child(
                field("Name").child(TextInput::new(&self.name)).child(
                    div()
                        .text_color(muted)
                        .child("Use lowercase letters, numbers, and single hyphens."),
                ),
            )
            .child(field("Label").child(TextInput::new(&self.label)))
            .child(field("Description (optional)").child(TextInput::new(&self.description)))
            .child(field("Prompt").child(TextInput::new(&self.prompt).min_lines(7.).max_lines(14.)))
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(cx.theme().colors.surface.well)
                    .text_color(muted)
                    .child(div().font_mono().child(destination))
                    .child(
                        "The generated Markdown works immediately. Edit it later to add advanced \
                         conditions or a trusted JavaScript predicate.",
                    ),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(danger).child(error)),
            );

        let this = cx.weak_entity();
        DialogShell::new(
            "suggestion-create-dialog",
            &self.focus,
            "New prompt suggestion",
        )
        .description(
            "Create a reusable composer prompt in your user profile or the current project.",
        )
        .child(body)
        .footer(
            Button::new("suggestion-create-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        )
        .footer(
            Button::new("suggestion-create-submit", "Create suggestion")
                .style(ButtonStyle::Solid)
                .disabled(self.busy || !complete)
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.submit(window, cx));
                }),
        )
    }
}
