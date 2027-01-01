//! The one dialog that creates and edits a template.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, prelude::*,
};
use nerve_client::contracts::{
    Layer, PromptTemplate, PromptTemplateKey, PromptTemplateSaveParams, PromptTemplateSource,
};
use nerve_ui::Atom;
use nerve_ui::components::{
    Button, ButtonStyle, DialogShell, DialogSize, FormField, ModalLayer, ModalOptions, RadioGroup,
    RadioOption, TextInput,
};
use nerve_ui::prelude::*;

use super::text::{CLIPBOARD, CURSOR, command_name, place, suggested_name};
use super::{Templates, layer, project_name};
use crate::hub::Hub;

/// What the dialog starts with.
pub enum Start {
    /// A new template with this text.
    New(String),
    /// Change this one; a built-in one is copied.
    Edit(PromptTemplate),
}

type OnSaved = Rc<dyn Fn(String, &mut Window, &mut App)>;
type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the dialog's owner does afterwards.
#[derive(Clone, Default)]
pub struct Done {
    /// Gets the command.
    pub saved: Option<OnSaved>,
    /// Runs after the dialog closed by any route.
    pub closed: Option<OnClose>,
}

struct TemplateDialog {
    templates: Entity<Templates>,
    original: Option<PromptTemplate>,
    /// The open project's id and name.
    project: Option<(String, String)>,
    scope: Layer,
    focus: FocusHandle,
    command: Entity<TextArea>,
    text: Entity<TextArea>,
    on_saved: Option<OnSaved>,
    busy: bool,
    error: Option<String>,
}

impl Focusable for TemplateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens the dialog. The focus goes back to what has it now.
pub fn open(
    hub: &Entity<Hub>,
    project: Option<&str>,
    start: Start,
    done: Done,
    window: &mut Window,
    cx: &mut App,
) {
    let templates = hub.read(cx).templates.clone();
    // The command is checked against what exists now.
    templates.update(cx, |t, cx| t.load(project, cx));
    let project = project.and_then(|id| {
        let name = project_name(hub, Some(id), cx)?;
        Some((id.to_string(), name))
    });
    let (original, name, text) = match start {
        Start::New(text) => (None, suggested_name(&text), text),
        Start::Edit(template) => {
            let (name, text) = (template.name.clone(), template.text.clone());
            (Some(template), name, text)
        }
    };
    let Done { saved, closed } = done;
    let view = cx.new(|cx: &mut Context<TemplateDialog>| {
        let command = cx.new(|cx| {
            let mut input = TextArea::new(cx)
                .single_line(true)
                .placeholder("push-check")
                .accessible_name("Command")
                .tab_stop();
            input.load_document(name, cx);
            input.select_all_text(cx);
            input
        });
        let field = cx.new(|cx| {
            let mut input = TextArea::new(cx)
                .placeholder("What the command inserts into the prompt")
                .accessible_name("Text")
                .tab_stop();
            input.set_atom_recognizer(Rc::new(chips), cx);
            input.load_document(text, cx);
            input
        });
        for input in [&command, &field] {
            cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                TextAreaEvent::Submit => this.save(window, cx),
                TextAreaEvent::Changed => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
        }
        cx.observe(&templates, |_, _, cx| cx.notify()).detach();
        let scope = original.as_ref().and_then(|t| layer(t.source));
        TemplateDialog {
            templates,
            original,
            project,
            scope: scope.unwrap_or(Layer::User),
            focus: cx.focus_handle(),
            command,
            text: field,
            on_saved: saved,
            busy: false,
            error: None,
        }
    });
    ModalLayer::open(
        view.clone(),
        ModalOptions {
            keep_on_outside_click: true,
            on_close: closed,
        },
        window,
        cx,
    );
    let focus = view.read(cx).command.focus_handle(cx);
    window.focus(&focus, cx);
}

/// The placeholders of `text` as chips.
fn chips(text: &str) -> Vec<Atom> {
    let find = |token: &'static str, label: &'static str, icon| {
        text.match_indices(token).map(move |(at, _)| Atom {
            range: at..at + token.len(),
            label: label.into(),
            icon,
            icon_color: TextColor::Accent,
            title: None,
            live: None,
        })
    };
    let mut all: Vec<Atom> = find(CURSOR, "Cursor", IconName::TextCursorInput)
        .chain(find(CLIPBOARD, "Clipboard", IconName::ClipboardPaste))
        .collect();
    all.sort_by_key(|chip| chip.range.start);
    all
}

impl TemplateDialog {
    fn project_id(&self) -> Option<&str> {
        self.project.as_ref().map(|(id, _)| id.as_str())
    }

    fn place(&mut self, token: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |input, cx| {
            let (text, caret) = place(input.text(), input.selected_range(), token);
            input.set_text(text, cx);
            input.select_range(caret..caret, cx);
        });
        window.focus(&self.text.focus_handle(cx), cx);
    }

    /// The buttons under the text that place a placeholder.
    fn placeholders(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, label: &'static str, icon, token, tip| {
            Button::new(id, label)
                .icon(icon)
                .style(ButtonStyle::Soft)
                .size(ControlSize::Small)
                .tooltip(tip, None)
                .on_click(cx.listener(move |this, _, window, cx| this.place(token, window, cx)))
        };
        h_flex()
            .gap_1()
            // The caret stays where the placeholder goes.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(
                Label::new("Insert")
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            )
            .child(button(
                "place-cursor",
                "Cursor",
                IconName::TextCursorInput,
                CURSOR,
                "Where you continue typing after the template is inserted",
            ))
            .child(button(
                "place-clipboard",
                "Clipboard",
                IconName::ClipboardPaste,
                CLIPBOARD,
                "Replaced with the text you copied last",
            ))
            .into_any_element()
    }

    /// Another template in the same place already has the command.
    fn taken(&self, name: &str, cx: &App) -> bool {
        let own = (self.original.as_ref())
            .is_some_and(|o| o.name == name && layer(o.source) == Some(self.scope));
        let templates = self.templates.read(cx);
        !own && templates.exists(name, self.scope, self.project_id())
    }

    /// What Save sends; `None` while it cannot.
    fn params(&self, cx: &App) -> Option<PromptTemplateSaveParams> {
        let name = command_name(self.command.read(cx).text());
        let text = self.text.read(cx).text().trim().to_string();
        if self.busy || name.is_empty() || text.is_empty() || self.taken(&name, cx) {
            return None;
        }
        let original = self.original.as_ref().and_then(|o| {
            Some(PromptTemplateKey {
                scope: layer(o.source)?,
                name: o.name.clone(),
            })
        });
        Some(PromptTemplateSaveParams {
            project_id: self.project_id().map(str::to_string),
            original,
            scope: self.scope,
            name,
            text,
            unreviewed: None,
        })
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(params) = self.params(cx) else {
            return;
        };
        let name = params.name.clone();
        let saving = self.templates.update(cx, |t, cx| t.save(params, cx));
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = saving.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        ModalLayer::close(window, cx);
                        if let Some(saved) = this.on_saved.clone() {
                            saved(name, window, cx);
                        }
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scopes(&self, cx: &mut Context<Self>) -> RadioGroup {
        let mut options = vec![RadioOption::new("user", "All projects").detail("Only for you")];
        if let Some((_, name)) = &self.project {
            options.push(
                RadioOption::new("project", "This project")
                    .detail(format!("Shared with everyone who works on {name}")),
            );
        }
        let this = cx.weak_entity();
        let selected = match self.scope {
            Layer::Project => "project",
            Layer::User => "user",
        };
        RadioGroup::new("template-scope", "Available in", options, selected).on_change(
            move |id: &SharedString, _, cx| {
                let scope = match id.as_ref() {
                    "project" => Layer::Project,
                    _ => Layer::User,
                };
                let _ = this.update(cx, |this, cx| {
                    this.scope = scope;
                    this.error = None;
                    cx.notify();
                });
            },
        )
    }
}

impl Render for TemplateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let typed = self.command.read(cx).text().trim().to_string();
        let name = command_name(&typed);
        let taken = !self.busy && self.taken(&name, cx);
        let builtin =
            (self.original.as_ref()).is_some_and(|o| o.source == PromptTemplateSource::Builtin);
        let title = match &self.original {
            Some(_) if builtin => "Customize template",
            Some(_) => "Edit template",
            None => "New template",
        };
        // Only what the user cannot see: a corrected command, or a copy.
        let hint = if !name.is_empty() && typed != name {
            Some(format!("Saved as /{name}"))
        } else {
            builtin.then(|| match self.scope {
                Layer::User => "Saves your own copy. Delete it to get the built-in back.".into(),
                Layer::Project => "Saves a copy that this project uses instead.".into(),
            })
        };
        let error = taken
            .then(|| format!("/{name} already exists"))
            .or_else(|| self.error.clone());
        let ready = self.params(cx).is_some();
        let placeholders = self.placeholders(cx);
        let scopes = self.scopes(cx);
        DialogShell::new("template-dialog", &self.focus, title)
            .size(DialogSize::Small)
            .child(
                FormField::new("Command")
                    .stacked()
                    .control(TextInput::new(&self.command).icon(IconName::SquareSlash))
                    .when_some(hint, |field, hint| field.hint(hint))
                    .error(error),
            )
            .child(
                FormField::new("Text")
                    .stacked()
                    // Grows with the text, then scrolls.
                    .control(TextInput::new(&self.text).min_lines(3.).max_lines(14.))
                    .hint(placeholders),
            )
            .child(FormField::new("Available in").stacked().control(scopes))
            .footer(
                Button::new("template-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("template-save", "Save")
                    .style(ButtonStyle::Solid)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}
