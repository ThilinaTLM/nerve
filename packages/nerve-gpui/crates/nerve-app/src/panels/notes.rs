//! The Scratch Notes panel: the project's notes as cards that hold only text,
//! newest first. The notes, drafts and saves are in [`crate::notes`]; the
//! panel keeps one editor per card. Titles, which the web app shows, are left
//! out: a note's first line says what it is.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, point, prelude::FluentBuilder, px, rems,
};
use nerve_ui::components::{
    Callout, Confirm, ConfirmDialog, EmptyState, PANEL_BODY_BOTTOM_PADDING, panel_scroll_body,
};
use nerve_ui::focus::focus_on_mouse_down;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::hub::Hub;
use crate::notes::{Conflict, Entry, Load, NotesModel};
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;

struct Editor {
    area: Entity<TextArea>,
    _subscriptions: [Subscription; 2],
}

pub struct NotesPanel {
    hub: Entity<Hub>,
    model: Entity<NotesModel>,
    /// The editor of each shown note, by note id.
    editors: HashMap<String, Editor>,
    scroll: ScrollHandle,
}

/// What a card shows of its note.
struct Card {
    id: String,
    area: Entity<TextArea>,
    saving: bool,
    deleting: bool,
    error: Option<SharedString>,
    conflict: Option<Conflict>,
}

impl NotesPanel {
    pub fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).notes.clone();
        cx.observe_in(&model, window, |this, _, window, cx| {
            this.sync_editors(window, cx);
            cx.notify();
        })
        .detach();
        Self {
            hub,
            model,
            editors: HashMap::new(),
            scroll: ScrollHandle::new(),
        }
    }

    /// One editor per shown note, with the note's text.
    fn sync_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let notes: Vec<(String, String)> = match model.shown() {
            Load::Ready(notes) => (notes.entries().iter())
                .map(|e| (e.id().to_string(), e.text().to_string()))
                .collect(),
            _ => Vec::new(),
        };
        let project = model.project().unwrap_or_default().to_string();
        self.editors
            .retain(|id, _| notes.iter().any(|(note, _)| note == id));
        for (id, text) in notes {
            match self.editors.get(&id) {
                Some(editor) if editor.area.read(cx).text() == text => {}
                Some(editor) => editor.area.update(cx, |a, cx| a.load_document(text, cx)),
                None => {
                    let editor = self.new_editor(&project, &id, text, window, cx);
                    self.editors.insert(id, editor);
                }
            }
        }
    }

    fn new_editor(
        &self,
        project: &str,
        id: &str,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Editor {
        let area = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .accessible_name("Note")
                .placeholder("Jot down notes for this project\u{2026}");
            area.load_document(text, cx);
            area
        });
        let key = (project.to_string(), id.to_string());
        let changes = cx.subscribe(&area, {
            let key = key.clone();
            move |this, area, event, cx| match event {
                TextAreaEvent::Changed => {
                    let text = area.read(cx).text().to_string();
                    this.model
                        .update(cx, |m, cx| m.edit(&key.0, &key.1, &text, cx));
                }
                TextAreaEvent::RevealCaret => this.reveal_caret(&area, cx),
                _ => {}
            }
        });
        let focus = area.read(cx).focus_handle_ref().clone();
        let blur = cx.on_blur(&focus, window, move |this, _, cx| {
            this.model.update(cx, |m, cx| m.save(&key.0, &key.1, cx));
        });
        Editor {
            area,
            _subscriptions: [changes, blur],
        }
    }

    /// Scrolls the list so that the caret of a note taller than it shows.
    fn reveal_caret(&self, area: &Entity<TextArea>, cx: &mut Context<Self>) {
        let Some(caret) = area.read(cx).caret_bounds() else {
            return;
        };
        let view = self.scroll.bounds();
        let margin = px(8.);
        let by = if caret.top() < view.top() + margin {
            view.top() + margin - caret.top()
        } else if caret.bottom() > view.bottom() - margin {
            view.bottom() - margin - caret.bottom()
        } else {
            return;
        };
        let offset = self.scroll.offset();
        self.scroll.set_offset(point(offset.x, offset.y + by));
        cx.notify();
    }

    // ---------- actions ----------

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let create = self.model.update(cx, |m, cx| m.create(String::new(), cx));
        cx.spawn_in(window, async move |this, cx| {
            let created = create.await;
            let _ = this.update_in(cx, |this, window, cx| match created {
                Ok(id) => {
                    this.sync_editors(window, cx);
                    this.scroll.set_offset(point(px(0.), px(0.)));
                    if let Some(editor) = this.editors.get(&id) {
                        let focus = editor.area.read(cx).focus_handle_ref().clone();
                        window.focus(&focus, cx);
                    }
                    cx.notify();
                }
                Err(error) => this.report("Could not add the note", error, cx),
            });
        })
        .detach();
    }

    fn save_as_new(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let create = self
            .model
            .update(cx, |m, cx| m.save_as_new(&project, id, cx));
        cx.spawn(async move |this, cx| {
            if let Err(error) = create.await {
                let _ = this.update(cx, |this, cx| {
                    this.report("Could not save the note", error, cx);
                });
            }
        })
        .detach();
    }

    /// Deletes an empty note at once and asks about one with text.
    fn ask_delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editors.get(id) else {
            return;
        };
        let Some(line) = first_line(editor.area.read(cx).text()) else {
            return self.delete(id, cx);
        };
        let (this, id) = (cx.weak_entity(), id.to_string());
        ConfirmDialog::open(
            Confirm {
                title: "Delete this note?".into(),
                description: Some(line),
                confirm_label: "Delete".into(),
                destructive: true,
            },
            move |_, cx| {
                let _ = this.update(cx, |this, cx| this.delete(&id, cx));
            },
            window,
            cx,
        );
    }

    fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let delete = self.model.update(cx, |m, cx| m.delete(&project, id, cx));
        cx.spawn(async move |this, cx| {
            if let Err(error) = delete.await {
                let _ = this.update(cx, |this, cx| {
                    this.report("Could not delete the note", error, cx);
                });
            }
        })
        .detach();
    }

    fn report(&self, title: &'static str, error: String, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| hub.fail(title, error, cx));
    }

    fn project(&self, cx: &App) -> Option<String> {
        self.model.read(cx).project().map(str::to_string)
    }

    // ---------- rendering ----------

    fn cards(&self, cx: &App) -> Vec<Card> {
        let Load::Ready(notes) = self.model.read(cx).shown() else {
            return Vec::new();
        };
        let card = |entry: &Entry| {
            Some(Card {
                id: entry.id().to_string(),
                area: self.editors.get(entry.id())?.area.clone(),
                saving: entry.is_saving(),
                deleting: entry.deleting,
                error: entry.error().map(|e| e.to_string().into()),
                conflict: entry.conflict(),
            })
        };
        notes.entries().iter().filter_map(card).collect()
    }

    fn card(&self, card: Card, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let id = card.id.clone();
        let group = SharedString::from(format!("note-{id}"));
        let notice = self.notice(&card, cx);
        // One slot beside the first line: saving, or delete.
        let corner = if card.saving || card.deleting {
            div()
                .p_1()
                .child(Spinner::new().size(IconSize::Small))
                .into_any_element()
        } else {
            let id = id.clone();
            IconButton::new(
                SharedString::from(format!("delete-note-{id}")),
                IconName::Trash2,
                "Delete note",
            )
            .tooltip(None)
            .visible_on_hover(group.clone())
            .on_click(cx.listener(move |this, _, window, cx| this.ask_delete(&id, window, cx)))
            .into_any_element()
        };
        let focus = card.area.read(cx).focus_handle_ref().clone();
        v_flex()
            .id(SharedString::from(format!("note-card-{id}")))
            .group(group)
            .flex_none()
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.card)
            .cursor_text()
            // A click beside or below the text goes to the text.
            .on_mouse_down(MouseButton::Left, focus_on_mouse_down(focus))
            .children(notice.map(|notice| div().px_2().pt_2().child(notice)))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_1()
                    .pl_3()
                    .pr_1()
                    .py_1p5()
                    .child(div().flex_1().min_w_0().py_0p5().child(card.area))
                    .child(div().flex_none().min_w(rems(1.375)).child(corner)),
            )
            .into_any_element()
    }

    /// The choice after a conflict, or a failed save. The buttons are below
    /// the message because a dock is narrow.
    fn notice(&self, card: &Card, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = card.id.clone();
        let key = |what: &str| SharedString::from(format!("{what}-note-{id}"));
        let button = |what: &str, label: &'static str| {
            Button::new(key(what), label)
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
        };
        // Runs a method of the model on this note.
        let run = |action: fn(&mut NotesModel, &str, &str, &mut Context<NotesModel>)| {
            let id = id.clone();
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                if let Some(project) = this.project(cx) {
                    this.model.update(cx, |m, cx| action(m, &project, &id, cx));
                }
            })
        };
        let (tone, title, text, buttons) = match (card.conflict, &card.error) {
            (Some(Conflict::Changed), _) => (
                Tone::Warning,
                "This note changed elsewhere",
                "Saving is paused until you choose a version.".into(),
                vec![
                    button("keep", "Keep mine").on_click(run(NotesModel::keep_mine)),
                    button("theirs", "Use theirs").on_click(run(NotesModel::use_theirs)),
                ],
            ),
            (Some(Conflict::Deleted), _) => {
                let note = id.clone();
                (
                    Tone::Warning,
                    "This note was deleted elsewhere",
                    "Your unsaved text is still here.".into(),
                    vec![
                        button("restore", "Save as new note").on_click(
                            cx.listener(move |this, _, _, cx| this.save_as_new(&note, cx)),
                        ),
                        button("discard", "Discard").on_click(run(NotesModel::discard)),
                    ],
                )
            }
            (None, Some(error)) => (
                Tone::Destructive,
                "Not saved",
                error.clone(),
                vec![button("retry", "Try again").on_click(run(NotesModel::save))],
            ),
            (None, None) => return None,
        };
        let callout = Callout::new(key("notice"), tone, title)
            .text(text)
            .below(h_flex().pt_2().gap_2().children(buttons));
        Some(callout.into_any_element())
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        if model.project().is_none() {
            return EmptyState::new("No project selected", "Select a project to see its notes.")
                .icon(IconName::NotebookPen)
                .into_any_element();
        }
        let creating = model.is_creating();
        match model.shown() {
            Load::Loading => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Load::Failed(error) => EmptyState::new("Could not load notes", error.to_string())
                .action(
                    Button::new("retry-notes", "Try again")
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.retry_load(cx));
                        })),
                )
                .into_any_element(),
            Load::Ready(notes) if notes.entries().is_empty() => EmptyState::new(
                "No notes yet",
                "Keep reminders and drafts for this project.",
            )
            .icon(IconName::NotebookPen)
            .action(
                Button::new("first-note", "New note")
                    .style(ButtonStyle::Outlined)
                    .icon(IconName::Plus)
                    .disabled(creating)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            )
            .into_any_element(),
            Load::Ready(_) => {
                let cards: Vec<_> = (self.cards(cx).into_iter())
                    .map(|card| self.card(card, cx))
                    .collect();
                panel_scroll_body(
                    "notes-scrollbar",
                    &self.scroll,
                    v_flex()
                        .id("notes-list")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .gap_2()
                        .pb(PANEL_BODY_BOTTOM_PADDING)
                        .children(cards),
                )
                .into_any_element()
            }
        }
    }
}

/// The first line with text, as the dialog quotes it.
fn first_line(text: &str) -> Option<SharedString> {
    const SHOWN: usize = 120;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(match line.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}\u{2026}", &line[..end]).into(),
        None => line.to_string().into(),
    })
}

impl Panel for NotesPanel {
    const ID: &'static str = "notes";
    const ICON: IconName = IconName::NotebookPen;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Scratch Notes".into()
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.set_visible(visible, cx));
    }
}

impl Render for NotesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let model = self.model.read(cx);
        let ready = match model.shown() {
            Load::Ready(notes) => Some(notes.entries().len()),
            _ => None,
        };
        let add = IconButton::new("add-note", IconName::Plus, "New note")
            .tooltip(None)
            .disabled(ready.is_none() || model.is_creating())
            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)));
        v_flex()
            .size_full()
            .child(
                PanelHeader::new("Notes")
                    .when_some(ready.filter(|n| *n > 0), |header, count| {
                        header.count(count.to_string())
                    })
                    .actions([add.into_any_element()]),
            )
            .child(self.body(cx))
    }
}
