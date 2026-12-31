//! Prompt templates in the editor: the list that opens for `/`, inserting one, and the
//! editing menu's Save as template.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, Entity, Focusable as _, InteractiveElement,
    IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, anchored, deferred,
    div, point, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::{PromptTemplate, PromptTemplateSource, PromptTemplateState};
use nerve_ui::components::MenuEntry;
use nerve_ui::prelude::*;
use nerve_ui::style::{Elevation, radius};

use super::{PromptEditor, PromptEditorEvent, TemplateNotice};
use crate::composer::completion::{Token, command_at, mention_at};
use crate::templates::dialog::{self, Done, Start};
use crate::templates::{Templates, review_target, text};

/// The list's width in rems, where the editor is wide enough.
const LIST_WIDTH: f32 = 32.;

/// What the editor needs to offer templates.
pub(super) struct Offered {
    model: Entity<Templates>,
    scroll: ScrollHandle,
    /// Where the editor is: the list is not wider.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// Waits for the clipboard; a newer insert replaces it.
    inserting: Option<Task<()>>,
    _changes: Subscription,
}

pub(super) struct TemplateList {
    token: Token,
    rows: Vec<PromptTemplate>,
    selected: usize,
}

fn caption(text: impl Into<SharedString>) -> Label {
    Label::new(text)
        .role(TextRole::Caption)
        .color(TextColor::Muted)
}

fn origin(template: &PromptTemplate) -> Option<&'static str> {
    if template.state != PromptTemplateState::Active {
        return Some("Needs review");
    }
    match template.source {
        PromptTemplateSource::Builtin => Some("Built-in"),
        PromptTemplateSource::User => None,
        PromptTemplateSource::Project => Some("Project"),
    }
}

impl PromptEditor {
    /// Offers prompt templates: `/command` inserts one, and the editing menu saves the
    /// text as one (the composer only).
    pub fn with_templates(mut self, cx: &mut Context<Self>) -> Self {
        let model = self.hub.read(cx).templates.clone();
        self.templates = Some(Offered {
            _changes: cx.observe(&model, |this, _, cx| {
                // What the open list shows was edited or deleted.
                this.refresh_templates(cx);
            }),
            model,
            scroll: ScrollHandle::new(),
            area: Default::default(),
            inserting: None,
        });
        let this = cx.weak_entity();
        self.input.update(cx, |input, _| {
            input.set_menu_entries(Rc::new(move |input| vec![save_entry(input, &this)]))
        });
        self
    }

    fn template_project(&self, cx: &App) -> Option<String> {
        self.context(cx).project_id
    }

    /// Follows the `/command` at the caret.
    pub(super) fn update_templates(&mut self, token: Option<Token>, cx: &mut Context<Self>) {
        let Some(offered) = &self.templates else {
            return;
        };
        let current = self.template_list.as_ref().map(|list| &list.token);
        if current == token.as_ref() && token.is_some() {
            return;
        }
        let Some(token) = token else {
            if self.template_list.take().is_some() {
                cx.notify();
            }
            return;
        };
        // A new `/`: the files may have changed since the last one.
        if token.query.is_empty() {
            let project = self.template_project(cx);
            (offered.model.clone()).update(cx, |t, cx| t.load(project.as_deref(), cx));
        }
        self.show_templates(token, None, cx);
    }

    /// Lists the matches; without one there is no list. `keep` stays selected.
    fn show_templates(&mut self, token: Token, keep: Option<&str>, cx: &mut Context<Self>) {
        let Some(offered) = &self.templates else {
            return;
        };
        let project = self.template_project(cx);
        let rows = (offered.model.read(cx).list(project.as_deref()))
            .map(|list| text::matching(&list.templates, &token.query))
            .unwrap_or_default();
        let selected = rows.iter().position(|t| Some(t.name.as_str()) == keep);
        if selected.is_none() {
            offered.scroll.scroll_to_item(0);
        }
        self.template_list = (!rows.is_empty()).then(|| TemplateList {
            token,
            rows,
            selected: selected.unwrap_or(0),
        });
        cx.notify();
    }

    /// The templates changed: the list shows what matches now, and opens if its token was
    /// typed before they arrived.
    fn refresh_templates(&mut self, cx: &mut Context<Self>) {
        match self.template_list.take() {
            Some(list) => {
                let row = &list.rows[list.selected];
                self.show_templates(list.token, Some(&row.name), cx);
                self.intercept_keys(cx);
            }
            // Only typing `/` reads the templates: a read that failed also gets here, and
            // reading again would never end.
            None if self.completion_dismissed.is_none() => {
                let input = self.input.read(cx);
                if let Some(token) = command_at(input.text(), input.cursor_offset()) {
                    self.show_templates(token, None, cx);
                    self.intercept_keys(cx);
                }
            }
            None => {}
        }
    }

    fn close_templates(&mut self, dismiss: bool, cx: &mut Context<Self>) {
        let Some(list) = self.template_list.take() else {
            return;
        };
        self.completion_dismissed = dismiss.then_some(list.token.range.start);
        self.intercept_keys(cx);
        cx.notify();
    }

    pub(super) fn navigate_templates(&mut self, key: NavKey, cx: &mut Context<Self>) {
        let (Some(list), Some(offered)) = (&mut self.template_list, &self.templates) else {
            return;
        };
        let len = list.rows.len();
        match key {
            NavKey::Up => list.selected = (list.selected + len - 1) % len,
            NavKey::Down => list.selected = (list.selected + 1) % len,
            NavKey::Enter | NavKey::Tab => {
                let row = list.selected;
                return self.choose_template(row, cx);
            }
            NavKey::Escape => return self.close_templates(true, cx),
        }
        offered.scroll.scroll_to_item(list.selected);
        cx.notify();
    }

    /// Inserts a row's template, or opens the review of one nobody approved.
    fn choose_template(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(list) = &self.template_list else {
            return;
        };
        let Some(template) = list.rows.get(row).cloned() else {
            return;
        };
        let range = list.token.range.clone();
        if template.state != PromptTemplateState::Active {
            self.close_templates(false, cx);
            let project = self.template_project(cx);
            if let Some(target) = review_target(&template, project.as_deref()) {
                self.hub
                    .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx));
            }
            return;
        }
        self.close_templates(true, cx);
        if !template.text.contains(text::CLIPBOARD) {
            return self.insert_template(range, &template.text, "", cx);
        }
        // A browser answers later, and only to a key or click like this one.
        let read = cx.read_from_clipboard_async();
        let before = (
            self.text(cx).to_string(),
            self.input.read(cx).selected_range(),
            self.context(cx).target,
        );
        let task = cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let input = this.input.read(cx);
                let same = input.text() == before.0
                    && input.selected_range() == before.1
                    && this.context(cx).target == before.2;
                if !same {
                    return;
                }
                let refused = read.is_err();
                let copied = (read.ok().flatten())
                    .and_then(|item| item.text())
                    .filter(|copied| !copied.trim_end_matches(['\r', '\n']).is_empty());
                this.insert_template(
                    range,
                    &template.text,
                    copied.as_deref().unwrap_or_default(),
                    cx,
                );
                if copied.is_none() {
                    let text = match refused {
                        true => "The browser did not allow reading the clipboard.",
                        false => "The clipboard has no text to insert.",
                    };
                    this.tell(text, cx);
                }
            });
        });
        if let Some(offered) = &mut self.templates {
            offered.inserting = Some(task);
        }
    }

    fn insert_template(
        &mut self,
        range: Range<usize>,
        template: &str,
        copied: &str,
        cx: &mut Context<Self>,
    ) {
        let (text, caret) = text::expand(template, copied);
        let caret = range.start + caret;
        self.input.update(cx, |input, cx| {
            input.replace_range(range, &text, cx);
            input.select_range(caret..caret, cx);
        });
        // A command or mention that the inserted text ends with opens nothing.
        let now = self.text(cx);
        self.completion_dismissed = command_at(now, caret)
            .or_else(|| mention_at(now, caret))
            .map(|token| token.range.start);
    }

    fn tell(&self, text: impl Into<String>, cx: &mut Context<Self>) {
        cx.emit(PromptEditorEvent::Template(TemplateNotice {
            text: text.into(),
            deleted: None,
        }));
    }

    fn delete_template(&mut self, row: usize, cx: &mut Context<Self>) {
        let template = (self.template_list.as_ref()).and_then(|list| list.rows.get(row).cloned());
        let (Some(template), Some(offered)) = (template, &self.templates) else {
            return;
        };
        let model = offered.model.clone();
        let project = self.template_project(cx);
        let deleting = model.update(cx, |t, cx| t.delete(&template, project.as_deref(), cx));
        // It would cover Undo.
        self.close_templates(true, cx);
        cx.spawn(async move |this, cx| {
            let result = deleting.await;
            let _ = this.update(cx, |_, cx| {
                cx.emit(match result {
                    Ok(()) => PromptEditorEvent::Template(TemplateNotice {
                        text: format!("Deleted /{}", template.name),
                        deleted: Some((template, project)),
                    }),
                    Err(error) => PromptEditorEvent::Error(error),
                });
            });
        })
        .detach();
    }

    fn edit_template(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let template = (self.template_list.as_ref()).and_then(|list| list.rows.get(row).cloned());
        if let Some(template) = template {
            self.close_templates(false, cx);
            self.open_dialog(Start::Edit(template), window, cx);
        }
    }

    /// The selection as a new template, else the whole prompt.
    fn save_as_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let text = input.selected_text().unwrap_or(input.text());
        let start = Start::New(text.trim().to_string());
        self.open_dialog(start, window, cx);
    }

    fn open_dialog(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        // The dialog gives the focus back to the prompt, not to a closed menu.
        window.focus(&self.input.focus_handle(cx), cx);
        let project = self.template_project(cx);
        let (saved, closed) = (cx.weak_entity(), cx.weak_entity());
        let done = Done {
            saved: Some(Rc::new(move |name, _, cx| {
                let _ = saved.update(cx, |this, cx| {
                    this.tell(format!("Saved. Type /{name} to insert it."), cx)
                });
            })),
            // The `/` the dialog was opened from is still at the caret.
            closed: Some(Rc::new(move |_, cx| {
                let _ = closed.update(cx, |this, cx| this.update_completion(cx));
            })),
        };
        dialog::open(&self.hub, project.as_deref(), start, done, window, cx);
    }

    /// Follows where the editor is, for the list.
    pub(super) fn track_area(
        &self,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let area = self.templates.as_ref().map(|t| t.area.clone());
        move |bounds, window, _| {
            if let (Some(area), Some(now)) = (&area, bounds.first())
                && area.replace(*now) != *now
            {
                window.refresh();
            }
        }
    }

    fn template_row(&self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.template_list.as_ref()?;
        let template = &list.rows[row];
        let c = cx.theme().colors.clone();
        let command = SharedString::from(format!("/{}", template.name));
        let waits = template.state != PromptTemplateState::Active;
        let name = Label::new(command.clone())
            .when(waits, |label| label.color(TextColor::Muted))
            .truncate();
        let edit = IconButton::new(("template-edit", row), IconName::Pencil, "Edit template")
            .size(ControlSize::Small)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.edit_template(row, window, cx)
            }));
        let delete = IconButton::new(
            ("template-delete", row),
            IconName::Trash2,
            "Delete template",
        )
        .size(ControlSize::Small)
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.delete_template(row, cx)
        }));
        let builtin = template.source == PromptTemplateSource::Builtin;
        Some(
            h_flex()
                .id(("template", row))
                .role(Role::ListBoxOption)
                .aria_label(command)
                .aria_selected(row == list.selected)
                .w_full()
                .flex_none()
                .gap_2()
                .px_2()
                .min_h(ControlSize::Large.height())
                .rounded(radius::MD)
                .cursor_pointer()
                .when(row == list.selected, |el| el.bg(c.ghost.selected))
                .hover(|el| el.bg(c.ghost.hover))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_template(row, cx)))
                .child(div().flex_none().max_w(gpui::relative(0.45)).child(name))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(caption(text::summary(&template.text)).truncate()),
                )
                .children(origin(template).map(caption))
                .child(
                    h_flex()
                        .flex_none()
                        .child(edit)
                        .when(!builtin, |el| el.child(delete)),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_templates(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (list, offered) = (self.template_list.as_ref()?, self.templates.as_ref()?);
        let caret = self.input.read(cx).caret_bounds()?;
        let area = offered.area.get();
        let width = rems(LIST_WIDTH)
            .to_pixels(window.rem_size())
            .min(area.size.width);
        let left = (caret.origin.x - px(8.)).min(area.right() - width);
        let scroll = offered.scroll.clone();
        let rows: Vec<_> = (0..list.rows.len())
            .filter_map(|row| self.template_row(row, cx))
            .collect();
        let panel = div()
            .id("template-popup")
            .elevation(Elevation::Elevated, cx)
            .occlude()
            .relative()
            .w(width)
            .p_1()
            // Its buttons leave the focus in the text.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_templates(true, cx)))
            .child(
                v_flex()
                    .id("template-list")
                    .role(Role::ListBox)
                    .aria_label("Prompt templates")
                    .max_h(rems(16.))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .children(rows),
            )
            .child(Scrollbar::new("template-scrollbar", scroll));
        Some(
            deferred(
                anchored()
                    .position(point(left, caret.origin.y - px(4.)))
                    .anchor(Anchor::BottomLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// The editing menu's entry.
fn save_entry(input: &TextArea, editor: &WeakEntity<PromptEditor>) -> MenuEntry {
    let label = match input.selected_text() {
        Some(_) => "Save as template",
        None => "Save prompt as template",
    };
    let editor = editor.clone();
    MenuEntry::item(label, move |window, cx| {
        let _ = editor.update(cx, |this, cx| this.save_as_template(window, cx));
    })
    .icon(IconName::SquareSlash)
    .disabled(input.text().trim().is_empty())
}

#[cfg(test)]
#[path = "tests/templates.rs"]
mod tests;
