//! Settings › Prompt templates: the project's, the user's and the built-in templates,
//! created and edited in the composer's dialog.

use gpui::{AnyElement, App, Context, Entity, EventEmitter, IntoElement, SharedString, Window};
use nerve_client::contracts::{PromptTemplate, PromptTemplateSource, PromptTemplateState};
use nerve_ui::components::{
    Button, ButtonStyle, Callout, EmptyState, IconButton, PageItem, TipBadge,
};
use nerve_ui::prelude::*;

use super::documents::AgentDocuments;
use super::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use super::ui::{Origin, OriginGroup};
use crate::hub::Hub;
use crate::templates::dialog::{self, Done, Start};
use crate::templates::{Templates, review_target, text};

pub struct PromptTemplatesPage {
    documents: Entity<AgentDocuments>,
    templates: Entity<Templates>,
    /// The template just deleted and its project, for Undo.
    deleted: Option<(PromptTemplate, Option<String>)>,
    /// The last delete or Undo that failed.
    error: Option<String>,
}

impl EventEmitter<PageEvent> for PromptTemplatesPage {}

impl PromptTemplatesPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let templates = documents.read(cx).hub().read(cx).templates.clone();
        cx.observe(&documents, |_, _, cx| cx.notify()).detach();
        cx.observe(&templates, |_, _, cx| cx.notify()).detach();
        let project = documents.read(cx).project_id().map(str::to_string);
        templates.update(cx, |t, cx| t.load(project.as_deref(), cx));
        Self {
            documents,
            templates,
            deleted: None,
            error: None,
        }
    }

    fn hub(&self, cx: &App) -> Entity<Hub> {
        self.documents.read(cx).hub().clone()
    }

    fn project(&self, cx: &App) -> Option<String> {
        self.documents.read(cx).project_id().map(str::to_string)
    }

    fn open(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        self.deleted = None;
        let (hub, project) = (self.hub(cx), self.project(cx));
        dialog::open(&hub, project.as_deref(), start, Done::default(), window, cx);
        cx.notify();
    }

    fn delete(&mut self, template: PromptTemplate, cx: &mut Context<Self>) {
        let project = self.project(cx);
        let deleting = self
            .templates
            .update(cx, |t, cx| t.delete(&template, project.as_deref(), cx));
        cx.spawn(async move |this, cx| {
            let result = deleting.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.deleted = Some((template, project));
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let Some((template, project)) = self.deleted.take() else {
            return;
        };
        let restoring = self
            .templates
            .update(cx, |t, cx| t.restore(&template, project.as_deref(), cx));
        cx.spawn(async move |this, cx| {
            let result = restoring.await;
            let _ = this.update(cx, |this, cx| {
                this.error = result.err();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn review(&self, template: &PromptTemplate, cx: &mut App) {
        if let Some(target) = review_target(template, self.project(cx).as_deref()) {
            self.hub(cx)
                .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
        }
    }

    fn item(
        &self,
        template: &PromptTemplate,
        all: &[PromptTemplate],
        cx: &mut Context<Self>,
    ) -> PageItem {
        let command = format!("/{}", template.name);
        let builtin = template.source == PromptTemplateSource::Builtin;
        let key = SharedString::from(format!("template-{}-{}", template.source, template.name));
        let mut item = PageItem::new(key.clone(), command.clone())
            .icon(IconName::SquareSlash)
            .summary(text::summary(&template.text))
            .muted(template.overridden)
            .no_chevron();
        if template.overridden {
            let by_project = all.iter().any(|t| {
                t.name == template.name
                    && t.source == PromptTemplateSource::Project
                    && t.state == PromptTemplateState::Active
            });
            item = item.badge(TipBadge::new(
                SharedString::from(format!("{key}-replaced")),
                match by_project {
                    true => "Replaced in project",
                    false => "Replaced by your copy",
                },
                "A template with the same command is used instead of this one.",
            ));
        }
        let waits = match template.state {
            PromptTemplateState::Active => None,
            PromptTemplateState::NeedsReview => Some("Waiting for your review"),
            PromptTemplateState::Declined => Some("Not used: you declined it"),
        };
        if let Some(waits) = waits {
            let (page, template) = (cx.weak_entity(), template.clone());
            item = item.problem(waits).problem_action("Review", move |_, cx| {
                let _ = page.update(cx, |this, cx| this.review(&template, cx));
            });
        }
        let editable = (self.templates.read(cx)).editable(template, self.project(cx).as_deref());
        if editable {
            let label = format!("{} {command}", if builtin { "Customize" } else { "Edit" });
            let (page, open) = (cx.weak_entity(), template.clone());
            let edit = template.clone();
            item = item
                .on_open(label.clone(), move |window, cx| {
                    let start = Start::Edit(open.clone());
                    let _ = page.update(cx, |this, cx| this.open(start, window, cx));
                })
                .action(
                    IconButton::new(
                        SharedString::from(format!("{key}-edit")),
                        IconName::Pencil,
                        label,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open(Start::Edit(edit.clone()), window, cx)
                    })),
                );
        }
        if !builtin {
            let template = template.clone();
            item = item.action(
                IconButton::new(
                    SharedString::from(format!("{key}-delete")),
                    IconName::Trash2,
                    format!("Delete {command}"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.delete(template.clone(), cx)
                })),
            );
        }
        item
    }

    /// The last delete, what failed, and the files that cannot be used.
    fn notices(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = Vec::new();
        if let Some((template, _)) = &self.deleted {
            let text = format!("Deleted /{}", template.name);
            let undo = Button::new("template-undo", "Undo")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(cx.listener(|this, _, _, cx| this.undo(cx)));
            let callout = Callout::new("template-deleted", Tone::Neutral, text).action(undo);
            blocks.push(("", callout.into_any_element()));
        }
        let templates = self.templates.read(cx);
        let failed = self.error.as_deref().or(templates.error());
        if let Some(error) = failed {
            let callout = Callout::new("template-error", Tone::Destructive, error.to_string());
            blocks.push(("", callout.into_any_element()));
        }
        let listed = templates.list(self.project(cx).as_deref());
        for (ix, problem) in listed.into_iter().flat_map(|l| &l.diagnostics).enumerate() {
            let text = format!("{}: {}", problem.path, problem.message);
            let id = SharedString::from(format!("template-problem-{ix}"));
            blocks.push(("", Callout::new(id, Tone::Warning, text).into_any_element()));
        }
        blocks
    }
}

impl SettingsPage for PromptTemplatesPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let new = Button::new("template-new", "New template")
            .icon(IconName::Plus)
            .style(ButtonStyle::Outlined)
            .on_click(
                cx.listener(|this, _, window, cx| this.open(Start::New(String::new()), window, cx)),
            );
        PageHeader {
            title: None,
            description: None,
            actions: vec![new.into_any_element()],
        }
    }

    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = self.notices(cx);
        let project = self.project(cx);
        let Some(list) = self.templates.read(cx).list(project.as_deref()).cloned() else {
            if self.templates.read(cx).error().is_none() {
                blocks.push(("", EmptyState::new("Loading…", "").into_any_element()));
            }
            return blocks;
        };
        let name = self.documents.read(cx).project_name(cx);
        for (source, origin, empty) in [
            (
                PromptTemplateSource::Project,
                Origin::Project,
                Some((
                    "No templates have been created for this project.",
                    "Create one and choose This project to share it with everyone who works on it.",
                )),
            ),
            (
                PromptTemplateSource::User,
                Origin::User,
                Some((
                    "You have not created any templates.",
                    "Select text in the prompt, right-click it and choose Save as template.",
                )),
            ),
            (PromptTemplateSource::Builtin, Origin::Builtin, None),
        ] {
            if source == PromptTemplateSource::Project && name.is_none() {
                continue;
            }
            let items: Vec<PageItem> = (list.templates.iter())
                .filter(|t| t.source == source)
                .map(|t| self.item(t, &list.templates, cx))
                .collect();
            let mut group = OriginGroup::new(origin, name.clone())
                .layers(false)
                .rows(items);
            if let Some((title, how)) = empty {
                group = group.empty(title, how, None);
            }
            blocks.push(("", group.into_any_element()));
        }
        blocks
    }

    fn ready(&self, cx: &App) -> bool {
        let project = self.project(cx);
        self.templates.read(cx).list(project.as_deref()).is_some()
    }
}
