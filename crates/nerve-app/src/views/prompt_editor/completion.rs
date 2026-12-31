//! The completion popup at the caret: `@` mentions of repositories, worktrees, pull
//! requests, issues, skills, tools, agents and launches, searched on the workbench channel
//! (`completion.search`) and inserted as plain `@…` text. The `/` list of prompt
//! templates (`templates.rs`) shares its keys and its place.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, anchored, deferred, div, point, prelude::FluentBuilder, px,
    rems,
};
use nerve_client::contracts::CompletionSearchParams;
use nerve_client::contracts::operations::CompletionSearch;
use nerve_ui::prelude::*;

use super::{PromptEditor, PromptEditorEvent};
use crate::composer::completion::{
    Row, SCOPED_ROWS, Token, command_at, mention_at, mention_rows, mention_scope,
};
use crate::composer::settings::{escape, skill_kind};

const DEBOUNCE: Duration = Duration::from_millis(90);
const LIMIT: u64 = 21;

pub(super) struct CompletionPopup {
    range: Range<usize>,
    query: String,
    rows: Vec<Row>,
    selected: usize,
    loading: bool,
    /// A source was still loading when it answered: the daemon tells when more came.
    awaiting: bool,
    /// Something changed while the search ran, so its answer may already be old.
    changed: bool,
    /// A source that could not answer (e.g. GitHub is not connected).
    note: Option<String>,
}

fn kind_icon(kind: &str) -> IconName {
    match kind {
        "repository" => IconName::GitBranch,
        "worktree" => IconName::FolderTree,
        "pull_request" => IconName::GitPullRequest,
        "issue" => IconName::CircleDot,
        "skill" => IconName::BookOpen,
        "tool" => IconName::Wrench,
        "agent_profile" | "subagent" => IconName::Bot,
        "launch" | "launch_definition" => IconName::Play,
        _ => IconName::AtSign,
    }
}

impl PromptEditor {
    /// Opens, updates or closes the popups for the token at the caret.
    pub(super) fn update_completion(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let input = self.input.read(cx);
            (input.text().to_string(), input.cursor_offset())
        };
        // A mention that shows as a chip is complete.
        let mention = mention_at(&text, cursor).filter(|token| {
            let atoms = self.input.read(cx).atoms();
            !(atoms.iter()).any(|a| a.range.start == token.range.start && cursor <= a.range.end)
        });
        let command = command_at(&text, cursor).filter(|_| self.templates.is_some());
        let start = mention.as_ref().or(command.as_ref()).map(|t| t.range.start);
        if start.is_none() || self.completion_dismissed != start {
            self.completion_dismissed = None;
        }
        let dismissed = self.completion_dismissed.is_some();
        self.update_mentions(mention.filter(|_| !dismissed), cx);
        self.update_templates(command.filter(|_| !dismissed), cx);
        self.intercept_keys(cx);
    }

    /// The arrows, Enter, Tab and Escape go to an open popup.
    pub(super) fn intercept_keys(&self, cx: &mut Context<Self>) {
        let open = self.completion.is_some() || self.template_list.is_some();
        self.input
            .update(cx, |i, _| i.set_intercept_navigation(open));
    }

    fn update_mentions(&mut self, token: Option<Token>, cx: &mut Context<Self>) {
        let Some(token) = token else {
            if self.completion.take().is_some() {
                cx.notify();
            }
            return;
        };
        let (rows, selected) = match &self.completion {
            Some(c) if c.query == token.query && c.range == token.range => return,
            Some(c) => (
                c.rows.clone(),
                c.selected.min(c.rows.len().saturating_sub(1)),
            ),
            None => Default::default(),
        };
        self.completion = Some(CompletionPopup {
            range: token.range,
            query: token.query.clone(),
            rows,
            selected,
            loading: true,
            awaiting: false,
            changed: false,
            note: None,
        });
        self.search_mentions(token.query, false, cx);
        cx.notify();
    }

    /// `completion.changed`: a search does not wait for repositories, pull requests
    /// and issues, so an open popup asks again once they arrive.
    pub(super) fn completions_changed(&mut self, project: Option<&str>, cx: &mut Context<Self>) {
        if self.completion.is_none() || self.context(cx).project_id.as_deref() != project {
            return;
        }
        let Some(popup) = self.completion.as_mut() else {
            return;
        };
        popup.changed = true;
        if popup.awaiting && !popup.loading {
            let query = popup.query.clone();
            self.search_mentions(query, true, cx);
        }
    }

    /// Searches after a short pause; a newer query replaces the pending one. An
    /// `again` for the same query keeps the selected row.
    fn search_mentions(&mut self, query: String, again: bool, cx: &mut Context<Self>) {
        let context = self.context(cx);
        let Some(project_id) = context.project_id else {
            return;
        };
        let conversation_id = context.conversation_id;
        let workbench = self.hub.read(cx).workbench.clone();
        self.completion_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, _| {
                if let Some(popup) = this.completion.as_mut() {
                    popup.changed = false;
                }
            })
            .ok();
            let result = workbench
                .request::<CompletionSearch>(&CompletionSearchParams {
                    project_id,
                    conversation_id,
                    q: query.clone(),
                    limit: mention_scope(&query).map_or(LIMIT, |_| SCOPED_ROWS),
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(popup) = this.completion.as_mut().filter(|c| c.query == query) else {
                    return;
                };
                popup.loading = false;
                popup.awaiting = false;
                match result {
                    Ok(result) => {
                        let rows = result
                            .items
                            .into_iter()
                            .map(|item| Row {
                                label: item
                                    .display_label
                                    .clone()
                                    .unwrap_or_else(|| item.label.clone()),
                                detail: item.detail.clone(),
                                apply: item.apply.clone().unwrap_or_else(|| item.label.clone()),
                                group: None,
                                available: item.available != Some(false),
                                off: item.enabled == Some(false),
                                reason: item.unavailable_reason.clone(),
                                kind: item.kind.to_string(),
                            })
                            .collect();
                        let kept = popup.rows.get(popup.selected).filter(|_| again);
                        let kept = kept.map(|row| row.apply.clone());
                        popup.rows = mention_rows(rows, &query);
                        popup.awaiting = result
                            .sources
                            .iter()
                            .any(|s| s.status.to_string() == "loading");
                        popup.note = result
                            .sources
                            .iter()
                            .find(|s| s.status.to_string() == "unavailable")
                            .and_then(|s| s.reason.clone().or(s.label.clone()));
                        popup.selected = kept
                            .and_then(|kept| popup.rows.iter().position(|r| r.apply == kept))
                            .unwrap_or(popup.selected)
                            .min(popup.rows.len().saturating_sub(1));
                    }
                    Err(e) => popup.note = Some(e.to_string()),
                }
                if popup.awaiting && popup.changed {
                    this.search_mentions(query, true, cx);
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn completion_navigate(&mut self, key: NavKey, cx: &mut Context<Self>) {
        if self.template_list.is_some() {
            return self.navigate_templates(key, cx);
        }
        let Some(popup) = self.completion.as_mut() else {
            if key == NavKey::Enter {
                self.request_submit(cx);
            }
            return;
        };
        let len = popup.rows.len();
        match key {
            NavKey::Up if len > 0 => popup.selected = (popup.selected + len - 1) % len,
            NavKey::Down if len > 0 => popup.selected = (popup.selected + 1) % len,
            NavKey::Enter | NavKey::Tab => {
                if len == 0 {
                    // Nothing to pick: Enter sends as usual.
                    let start = popup.range.start;
                    self.close_completion(Some(start), cx);
                    if key == NavKey::Enter {
                        self.request_submit(cx);
                    }
                    return;
                }
                let ix = popup.selected;
                self.accept_completion(ix, cx);
                return;
            }
            NavKey::Escape => {
                let start = popup.range.start;
                self.close_completion(Some(start), cx);
                return;
            }
            _ => {}
        }
        self.scroll_completion_to_selected();
        cx.notify();
    }

    /// Scrolls the selected row (and its group label, for a group's first
    /// row) into view; the list's children are labels and rows in order.
    fn scroll_completion_to_selected(&self) {
        let Some(popup) = self.completion.as_ref() else {
            return;
        };
        let mut child = 0;
        let mut last_group: Option<&String> = None;
        for (ix, row) in popup.rows.iter().enumerate() {
            if row.group.is_some() && row.group.as_ref() != last_group {
                child += 1;
                last_group = row.group.as_ref();
            }
            if ix == popup.selected {
                let first_in_group = ix == 0 || popup.rows[ix - 1].group != row.group;
                let target = if first_in_group && child > 0 {
                    child - 1
                } else {
                    child
                };
                self.completion_scroll.scroll_to_item(target);
                return;
            }
            child += 1;
        }
    }

    fn close_completion(&mut self, dismissed_at: Option<usize>, cx: &mut Context<Self>) {
        self.completion = None;
        self.completion_dismissed = dismissed_at;
        self.completion_task = None;
        self.intercept_keys(cx);
        cx.notify();
    }

    fn accept_completion(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(popup) = self.completion.take() else {
            return;
        };
        let Some(row) = popup.rows.get(ix).cloned() else {
            return;
        };
        if !row.available {
            self.completion = Some(popup);
            return;
        }
        self.intercept_keys(cx);
        let mut text = row.apply.clone();
        if !text.starts_with('@') && !text.starts_with("\"@") {
            text.insert(0, '@');
        }
        text.push(' ');
        self.input
            .update(cx, |i, cx| i.replace_range(popup.range, &text, cx));
        if row.kind == "skill" {
            self.enable_mentioned_skill(&row.apply, cx);
        }
        cx.notify();
    }

    /// A skill mentioned from the popup is turned on for this conversation
    /// (or draft) when it is off, as the web's "Enable & insert".
    fn enable_mentioned_skill(&mut self, apply: &str, cx: &mut Context<Self>) {
        let context = self.context(cx);
        let (Some(target), Some(state)) = (context.target, context.state) else {
            return;
        };
        let name = apply.trim_start_matches('@').trim_start_matches("skill:");
        let project = context.project_id.unwrap_or_default();
        let state_entity = state;
        let state = state_entity.read(cx);
        let Some(skill) = state
            .skills(&project)
            .iter()
            .find(|s| s.name == name)
            .cloned()
        else {
            return;
        };
        let Some(view) = state.view(&target) else {
            return;
        };
        let source = skill.source.to_string();
        let kind = skill_kind(&source);
        if view.resolution.skill_enabled(kind, &skill.name) {
            return;
        }
        let pointer = format!("/skills/{}/{}", escape(kind), escape(&skill.name));
        if let Some(profile) = view.resolution.locked_by(&pointer) {
            cx.emit(PromptEditorEvent::Error(format!(
                "{} stays off: the {profile} profile requires it.",
                skill.name
            )));
            return;
        }
        state_entity.update(cx, |s, cx| s.set_skill(&target, &skill, true, cx));
    }

    pub(super) fn render_completion(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let popup = self.completion.as_ref()?;
        let caret = self.input.read(cx).caret_bounds()?;
        let c = cx.theme().colors.clone();
        let footer = popup.note.clone();
        let mut list = v_flex()
            .id("completion-list")
            .max_h(rems(18.))
            .overflow_y_scroll()
            .track_scroll(&self.completion_scroll);
        let mut last_group: Option<String> = None;
        for (ix, row) in popup.rows.iter().enumerate() {
            if row.group != last_group {
                if let Some(group) = &row.group {
                    list = list.child(
                        h_flex()
                            .h(rems(1.5))
                            .flex_none()
                            .child(GroupLabel::new(group.clone()).dense()),
                    );
                }
                last_group = row.group.clone();
            }
            let selected = ix == popup.selected;
            list = list.child(
                h_flex()
                    .id(("completion-row", ix))
                    .gap_2()
                    .px_2()
                    .h(ControlSize::Medium.height())
                    .flex_none()
                    .rounded_md()
                    .when(selected, |el| el.bg(c.ghost.selected))
                    .hover(|el| el.bg(c.ghost.hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(popup) = this.completion.as_mut() {
                            popup.selected = ix;
                        }
                        this.accept_completion(ix, cx);
                    }))
                    .child(
                        Icon::new(kind_icon(&row.kind))
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    )
                    // The label keeps its width (up to 60%); the detail truncates.
                    .child(
                        div().flex_none().max_w(gpui::relative(0.6)).child(
                            Label::new(row.label.clone())
                                .color(if row.available {
                                    TextColor::Default
                                } else {
                                    TextColor::Disabled
                                })
                                .truncate(),
                        ),
                    )
                    .child(
                        div().flex_1().min_w_0().flex().justify_end().children(
                            row.reason
                                .clone()
                                .filter(|_| !row.available)
                                .or_else(|| {
                                    (row.off && row.kind == "skill")
                                        .then(|| "Off · turns on when mentioned".to_string())
                                })
                                .or_else(|| row.detail.clone())
                                .map(|d| {
                                    Label::new(d)
                                        .role(TextRole::Caption)
                                        .color(TextColor::Muted)
                                        .truncate()
                                }),
                        ),
                    ),
            );
        }
        let empty = popup.rows.is_empty();
        let loading = popup.loading;
        let query_empty = popup.query.is_empty();
        let panel = v_flex()
            .id("completion-popup")
            .w(rems(26.))
            .p_1()
            .rounded_lg()
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.elevated)
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_completion(None, cx)))
            .child(div().relative().child(list).child(Scrollbar::new(
                "completion-scrollbar",
                self.completion_scroll.clone(),
            )))
            .when(empty, |el| {
                el.child(
                    div().px_2().py_1p5().child(
                        Label::new(if loading {
                            "Searching…".to_string()
                        } else if query_empty {
                            "Nothing to suggest yet".to_string()
                        } else {
                            "No matches".to_string()
                        })
                        .color(TextColor::Muted),
                    ),
                )
            })
            .children(footer.map(|f| {
                div()
                    .px_2()
                    .pt_1()
                    .border_t_1()
                    .border_color(c.border.variant)
                    .child(
                        Label::new(f)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
            }));
        Some(
            deferred(
                anchored()
                    .position(point(caret.origin.x - px(8.), caret.origin.y - px(4.)))
                    .anchor(Anchor::BottomLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
