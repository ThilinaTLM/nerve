//! The completion popup at the caret: `/commands` at the start of the
//! prompt (run at once, nothing is sent) and `@` mentions of files, folders,
//! pull requests, issues, skills, tools, agents and launches, searched on the
//! workbench channel (`completion.search`) and inserted as plain `@…` text.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::CompletionSearchParams;
use nerve_client::contracts::operations::CompletionSearch;
use nerve_ui::prelude::*;

use super::Composer;
use crate::composer::completion::{
    Row, TokenKind, arrange_mentions, parse_slash, slash_rows, token_at,
};
use crate::composer::settings::{escape, skill_kind};

const DEBOUNCE: Duration = Duration::from_millis(90);
const LIMIT: u64 = 21;

pub(super) struct CompletionPopup {
    kind: TokenKind,
    range: Range<usize>,
    query: String,
    rows: Vec<Row>,
    selected: usize,
    loading: bool,
    /// A source that could not answer (e.g. GitHub is not connected).
    note: Option<String>,
}

fn kind_icon(kind: &str) -> IconName {
    match kind {
        "file" => IconName::File,
        "directory" => IconName::Folder,
        "pull_request" => IconName::GitPullRequest,
        "issue" => IconName::CircleDot,
        "skill" => IconName::BookOpen,
        "tool" => IconName::Wrench,
        "agent_profile" | "subagent" => IconName::Bot,
        "launch" | "launch_definition" => IconName::Play,
        "slash" => IconName::SquareSlash,
        _ => IconName::AtSign,
    }
}

impl Composer {
    /// Opens, updates or closes the popup for the token at the caret.
    pub(super) fn update_completion(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let input = self.input.read(cx);
            (input.text().to_string(), input.cursor_offset())
        };
        let token = token_at(&text, cursor);
        let Some(token) = token.filter(|t| self.completion_dismissed != Some(t.range.start)) else {
            if self.completion.take().is_some() {
                self.input
                    .update(cx, |i, _| i.set_intercept_navigation(false));
                cx.notify();
            }
            if token_at(&text, cursor).is_none() {
                self.completion_dismissed = None;
            }
            return;
        };
        if self.completion.as_ref().is_some_and(|c| {
            c.kind == token.kind && c.query == token.query && c.range == token.range
        }) {
            return;
        }
        let rows = match token.kind {
            TokenKind::Slash => self.slash_rows(&token.query, cx),
            TokenKind::Mention => self
                .completion
                .as_ref()
                .filter(|c| c.kind == TokenKind::Mention)
                .map(|c| c.rows.clone())
                .unwrap_or_default(),
        };
        if token.kind == TokenKind::Slash && rows.is_empty() {
            self.completion = None;
            self.input
                .update(cx, |i, _| i.set_intercept_navigation(false));
            cx.notify();
            return;
        }
        let selected = self
            .completion
            .as_ref()
            .map_or(0, |c| c.selected.min(rows.len().saturating_sub(1)));
        self.completion = Some(CompletionPopup {
            kind: token.kind,
            range: token.range.clone(),
            query: token.query.clone(),
            rows,
            selected,
            loading: token.kind == TokenKind::Mention,
            note: None,
        });
        self.input
            .update(cx, |i, _| i.set_intercept_navigation(true));
        if token.kind == TokenKind::Mention {
            self.search_mentions(token.query, cx);
        }
        cx.notify();
    }

    fn slash_rows(&self, query: &str, cx: &gpui::App) -> Vec<Row> {
        let state = self.state.read(cx);
        let commands: Vec<(String, Option<String>)> = state
            .slash
            .iter()
            .map(|item| (item.label.clone(), item.detail.clone()))
            .collect();
        let project = self.project_id(cx).unwrap_or_default();
        let profiles: Vec<(String, String)> = state
            .profiles(&project)
            .iter()
            .filter(|p| p.usable_by_lead && p.applicable && p.error.is_none())
            .map(|p| (p.name.clone(), p.label.clone()))
            .collect();
        // `/abort` whenever Stop would show.
        let running = self.store.read(cx).has_stoppable_work(cx);
        slash_rows(&commands, &profiles, running, query)
    }

    /// Searches after a short pause; a newer query replaces the pending one.
    fn search_mentions(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(project_id) = self.project_id(cx) else {
            return;
        };
        let conversation_id = self.conversation_id().map(str::to_string);
        let workbench = self.store.read(cx).workbench.clone();
        self.completion_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let result = workbench
                .request::<CompletionSearch>(&CompletionSearchParams {
                    project_id,
                    conversation_id,
                    q: query.clone(),
                    limit: LIMIT.try_into().expect("non-zero"),
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(popup) = this.completion.as_mut().filter(|c| c.query == query) else {
                    return;
                };
                popup.loading = false;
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
                        popup.rows = arrange_mentions(rows, query.is_empty());
                        popup.note = result
                            .sources
                            .iter()
                            .find(|s| s.status.to_string() == "unavailable")
                            .and_then(|s| s.reason.clone().or(s.label.clone()));
                        popup.selected = popup.selected.min(popup.rows.len().saturating_sub(1));
                    }
                    Err(e) => popup.note = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn completion_navigate(
        &mut self,
        key: NavKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(popup) = self.completion.as_mut() else {
            if key == NavKey::Enter {
                self.send(window, cx);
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
                        self.send(window, cx);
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
        self.input
            .update(cx, |i, _| i.set_intercept_navigation(false));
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
        self.input
            .update(cx, |i, _| i.set_intercept_navigation(false));
        match popup.kind {
            TokenKind::Slash => {
                // Slash commands run at once; nothing is sent to the agent.
                self.input.update(cx, |i, cx| i.clear(cx));
                if let Some(command) = parse_slash(&row.apply) {
                    self.run_slash(command, cx);
                }
            }
            TokenKind::Mention => {
                let mut text = row.apply.clone();
                if !text.starts_with('@') && !text.starts_with("\"@") {
                    text.insert(0, '@');
                }
                // A folder keeps the popup going for its contents.
                let keep_open = row.kind == "directory" && text.ends_with('/');
                if !keep_open {
                    text.push(' ');
                }
                let range = popup.range.clone();
                self.input.update(cx, |i, cx| {
                    if keep_open {
                        i.replace_range_as_typed(range, &text, cx)
                    } else {
                        i.replace_range(range, &text, cx)
                    }
                });
                if keep_open {
                    self.update_completion(cx);
                }
                if row.kind == "skill" {
                    self.enable_mentioned_skill(&row.apply, cx);
                }
            }
        }
        cx.notify();
    }

    /// A skill mentioned from the popup is turned on for this conversation
    /// (or draft) when it is off, as the web's "Enable & insert".
    fn enable_mentioned_skill(&mut self, apply: &str, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let name = apply.trim_start_matches('@').trim_start_matches("skill:");
        let project = self.project_id(cx).unwrap_or_default();
        let state = self.state.read(cx);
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
            self.error = Some(format!(
                "{} stays off: the {profile} profile requires it.",
                skill.name
            ));
            return;
        }
        self.state
            .update(cx, |s, cx| s.set_skill(&target, &skill, true, cx));
    }

    pub(super) fn render_completion(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let popup = self.completion.as_ref()?;
        let caret = self.input.read(cx).caret_bounds()?;
        let c = cx.theme().colors.clone();
        let footer = match popup.kind {
            TokenKind::Slash => Some("Runs now — nothing is sent to the agent".to_string()),
            TokenKind::Mention => popup.note.clone(),
        };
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
