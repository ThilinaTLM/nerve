//! The centre's empty states: a hero (project avatar with the Nerve badge,
//! name, headline) over a faint dot field. The launchpad (no tab open) adds
//! "New conversation" and the project's recent conversations; a draft tab
//! shows the shorter "The cursor is yours." hero above its composer.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, Global, Image, ImageFormat,
    InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, Render, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Task, Window, canvas, div, fill,
    img, px, rems, size,
};
use nerve_client::contracts::ConversationSummary;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::actions::OpenFolder;
use crate::activity::Indicator;
use crate::attention::entries::{project_review, review_reminder};
use crate::conversation_item::{glyph, state_label, tooltip_lines};
use crate::conversation_list::{last_prompt_at, plain_title, recent, relative_time};
use crate::hub::{DaemonAccess, Hub};
use crate::model::assign;
use crate::project_index::ConversationsChanged;
use crate::settings_target::SettingsTarget;

/// How many recent conversations the launchpad shows.
const RECENT: usize = 5;
/// How often the relative times are brought up to date.
const CLOCK: Duration = Duration::from_secs(60);
/// Dot spacing (`1.375rem`) and how far the field reaches (60% of the
/// farthest-corner radius).
const DOT_STEP: f32 = 1.375;
const DOT_REACH: f32 = 0.6;

pub type StartHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A card of the "Recent" list.
#[derive(PartialEq)]
struct Recent {
    conversation: ConversationSummary,
    indicator: Indicator,
    age: String,
}

pub struct Launchpad {
    hub: Entity<Hub>,
    on_start: StartHandler,
    /// The selected project's conversations, newest prompt first.
    recent: Vec<Recent>,
    _subscriptions: Vec<gpui::Subscription>,
    _clock: Task<()>,
}

impl Launchpad {
    /// `on_start` opens a draft and focuses its composer.
    pub fn new(hub: Entity<Hub>, on_start: StartHandler, cx: &mut Context<Self>) -> Self {
        let index = hub.read(cx).index.clone();
        let subscriptions = vec![
            cx.observe(&index, |this, _, cx| {
                this.refresh_recent(cx);
                cx.notify();
            }),
            cx.subscribe(&index, |this, _, changed: &ConversationsChanged, cx| {
                if this.hub.read(cx).selected_project(cx) == Some(&changed.project_id) {
                    this.refresh_recent(cx);
                }
            }),
            cx.observe(&hub.read(cx).open.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).attention.clone(), |_, _, cx| cx.notify()),
        ];
        let mut launchpad = Self {
            hub,
            on_start,
            recent: Vec::new(),
            _subscriptions: subscriptions,
            _clock: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(CLOCK).await;
                    if this.update(cx, Self::refresh_recent).is_err() {
                        break;
                    }
                }
            }),
        };
        launchpad.refresh_recent(cx);
        launchpad
    }

    fn refresh_recent(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let conversations = hub
            .selected_project(cx)
            .map_or(&[][..], |id| hub.index.read(cx).conversations(id, cx));
        let cards = recent(conversations, RECENT)
            .into_iter()
            .map(|conversation| Recent {
                indicator: hub.indicator(conversation, cx),
                age: relative_time(last_prompt_at(conversation)),
                conversation: conversation.clone(),
            })
            .collect();
        if assign(&mut self.recent, cards) {
            cx.notify();
        }
    }

    /// A card: the state's glyph, a title of up to two lines, the state in
    /// words and the age.
    fn recent_card(&self, recent: &Recent, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let (hover, active, focus) = (c.element.hover, c.element.active, c.border.focused);
        let conversation = &recent.conversation;
        let tooltip = tooltip_lines(conversation, recent.indicator);
        let (hub, id) = (self.hub.clone(), conversation.id.clone());
        // The glyph, state and age sit on the title's first line.
        let first_line = || h_flex().flex_none().h(TextRole::Ui.line_height());
        div()
            .id(SharedString::from(format!("recent-{id}")))
            .role(Role::Button)
            .aria_label(tooltip.join(", "))
            .tab_index(0)
            .flex()
            .items_start()
            .w_full()
            .min_w_0()
            .px_3()
            .py_2()
            .gap_2p5()
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.variant)
            .bg(c.surface.card)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .text_left()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(active))
            .focus_visible(move |s| s.border_color(focus))
            .tooltip(Tooltip::text(tooltip.join("\n")))
            .on_click(move |_, _, cx| {
                hub.update(cx, |hub, cx| hub.open_conversation(id.clone(), cx))
            })
            .child(first_line().w(rems(0.875)).justify_center().child(glyph(
                recent.indicator,
                false,
                c,
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(plain_title(&conversation.title)),
            )
            .child(
                first_line()
                    .gap_2()
                    .children(
                        state_label(conversation, recent.indicator).map(|(text, color)| {
                            Label::new(text).role(TextRole::Caption).color(color)
                        }),
                    )
                    .child(
                        h_flex().min_w(rems(1.75)).justify_end().child(
                            Label::new(recent.age.clone())
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// Under the launchpad's hero: the one thing to do, and what is recent.
    fn actions(&self, has_project: bool, cx: &App) -> AnyElement {
        let button = if has_project {
            let on_start = self.on_start.clone();
            Button::new("launchpad-new", "New conversation")
                .icon(IconName::Plus)
                .on_click(move |_, window, cx| on_start(window, cx))
        } else {
            Button::new("launchpad-open-folder", "Open folder")
                .icon(IconName::FolderOpen)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenFolder), cx))
        };
        let cards: Vec<_> = self
            .recent
            .iter()
            .filter(|_| has_project)
            .map(|recent| self.recent_card(recent, cx))
            .collect();
        v_flex()
            .w_full()
            .items_center()
            .child(
                div().mt_5().w(rems(12.)).child(
                    button
                        .style(ButtonStyle::Solid)
                        .size(ControlSize::Large)
                        .full_width(),
                ),
            )
            .when(!cards.is_empty(), |el| {
                el.child(
                    v_flex()
                        .id("recent")
                        .role(Role::Group)
                        .aria_label("Recent conversations")
                        .mt_8()
                        .w_full()
                        .max_w(rems(30.))
                        .gap_1p5()
                        .child(
                            h_flex().child(
                                Label::new("Recent")
                                    .role(TextRole::Caption)
                                    .color(TextColor::Muted),
                            ),
                        )
                        .children(cards),
                )
            })
            .into_any_element()
    }
}

impl Render for Launchpad {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let hub = self.hub.read(cx);
        let draft = hub.tabs(cx).active_draft().map(|d| d.project_id.clone());
        let project_id = draft
            .clone()
            .or_else(|| hub.selected_project(cx).map(str::to_string));
        let project = project_id
            .as_deref()
            .and_then(|id| hub.project(id, cx))
            .map(|p| (p.id.clone(), p.name.clone()));
        let launchpad = draft.is_none();
        let (headline, message) = match (launchpad, &project) {
            (true, Some(_)) => ("Let's give this repo a plot twist.", None),
            (true, None) => ("No project open", None),
            (false, _) => (
                "The cursor is yours.",
                Some(
                    "Bring the question. Nerve will bring the map, the tools, and the \
                     follow-through.",
                ),
            ),
        };
        let actions = launchpad.then(|| self.actions(project.is_some(), cx));
        let c = cx.theme().colors.clone();
        let reminder = (!launchpad)
            .then(|| {
                project_id
                    .as_deref()
                    .and_then(|id| self.review_reminder(id, cx))
            })
            .flatten();
        let dots = c.border.default;

        div()
            .id("launchpad")
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                // It has no hitbox, so it never takes the pointer.
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paint_dots(bounds, dots, window),
                )
                .absolute()
                .inset_0(),
            )
            .child(
                v_flex()
                    .id("launchpad-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .min_h_full()
                            .w_full()
                            .p_6()
                            .items_center()
                            .justify_center()
                            .text_center()
                            .child(
                                v_flex()
                                    .relative()
                                    .w_full()
                                    .max_w(rems(42.))
                                    .items_center()
                                    .child(hero(project, launchpad, headline, message, &c))
                                    // Hangs below, outside the flow: it loads
                                    // late and must not move the content.
                                    .children(reminder.map(|reminder| {
                                        div()
                                            .absolute()
                                            .top_full()
                                            .left_0()
                                            .right_0()
                                            .pt_6()
                                            .flex()
                                            .justify_center()
                                            .child(reminder)
                                    }))
                                    .children(actions),
                            ),
                    ),
            )
    }
}

impl Launchpad {
    /// "N project files need your review · Review": one line while items of
    /// the draft's project wait, opening the first one's settings page.
    fn review_reminder(&self, project_id: &str, cx: &App) -> Option<AnyElement> {
        let attention = self.hub.read(cx).attention.read(cx);
        if attention.project_id() != Some(project_id) {
            return None;
        }
        let entries = attention.entries();
        let waiting: Vec<_> = project_review(&entries).collect();
        let first = waiting.first()?.target.clone()?;
        let text = review_reminder(waiting.len());
        let target = SettingsTarget {
            project_id: Some(project_id.to_string()),
            item: first.item,
            ..SettingsTarget::page(first.page)
        };
        let hub = self.hub.clone();
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning);
        Some(
            h_flex()
                .id("review-reminder")
                .role(Role::Button)
                .aria_label(SharedString::from(format!("{text} Review")))
                .tab_index(0)
                .cursor_pointer()
                .h(rems(1.75))
                .gap_1p5()
                .pl_2p5()
                .pr_2()
                .rounded_full()
                .border_1()
                .border_color(warning.border)
                .bg(warning.background)
                .text_role(TextRole::Caption)
                .text_color(c.text.default)
                .focus_visible(|s| s.border_color(c.border.focused))
                .child(
                    Icon::new(IconName::ShieldCheck)
                        .size(IconSize::Small)
                        .color(Tone::Warning),
                )
                .child(text)
                .child(
                    h_flex()
                        .ml_1()
                        .text_color(c.text.accent)
                        .child("Review")
                        .child(
                            Icon::new(IconName::ChevronRight)
                                .size(IconSize::Small)
                                .color(TextColor::Accent),
                        ),
                )
                .on_click(move |_, _, cx| {
                    let target = target.clone();
                    hub.update(cx, |hub, cx| hub.open_settings(target, cx));
                })
                .into_any_element(),
        )
    }
}

/// Avatar, name, headline and message.
fn hero(
    project: Option<(String, String)>,
    launchpad: bool,
    headline: &'static str,
    message: Option<&'static str>,
    c: &nerve_ui::theme::Colors,
) -> AnyElement {
    let avatar_size = if launchpad { rems(4.) } else { rems(3.5) };
    let message = message.map(|message| {
        div()
            .max_w(rems(24.))
            .text_role(TextRole::Ui)
            .line_height(rems(1.3125))
            .text_color(c.text.muted)
            .child(message)
    });
    match project {
        Some((id, name)) => v_flex()
            .items_center()
            .child(
                div()
                    .relative()
                    .child(ProjectAvatar::new(id, name.clone(), avatar_size))
                    .child(
                        nerve_badge(rems(1.5), c)
                            .absolute()
                            .right(rems(-0.375))
                            .bottom(rems(-0.375)),
                    ),
            )
            .child(
                div()
                    .mt_4()
                    .max_w_full()
                    .truncate()
                    .text_role(TextRole::Heading)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text.default)
                    .child(name),
            )
            // Alone, the headline is a quiet line under the name.
            .child(match message {
                None => div()
                    .mt_1()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .child(headline),
                Some(message) => v_flex()
                    .mt_5()
                    .items_center()
                    .text_role(TextRole::Body)
                    .text_color(c.text.default)
                    .child(headline)
                    .child(div().mt_1().child(message)),
            })
            .into_any_element(),
        None => {
            let tile = |size: gpui::Rems, bg: gpui::Hsla, dx: f32| {
                div()
                    .absolute()
                    .size(size)
                    .left(rems(dx))
                    .rounded(radius::LG)
                    .border_1()
                    .border_color(c.border.variant)
                    .bg(bg)
            };
            v_flex()
                .items_center()
                .child(
                    div()
                        .relative()
                        .size(rems(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(tile(rems(4.), c.element.background, 0.5))
                        .child(tile(rems(3.5), c.surface.editor, 0.75))
                        .child(nerve_badge(rems(3.), c)),
                )
                .child(
                    div()
                        .mt_4()
                        .text_role(TextRole::Heading)
                        .text_color(c.text.default)
                        .child(headline),
                )
                .children(message.map(|message| div().mt_2().child(message)))
                .into_any_element()
        }
    }
}

/// The Nerve mark on a foreground-coloured tile, ringed in the surface
/// colour so it can overlap an avatar's corner.
fn nerve_badge(badge: gpui::Rems, c: &nerve_ui::theme::Colors) -> gpui::Div {
    div()
        .flex_none()
        .size(badge)
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::LG)
        .border_2()
        .border_color(c.surface.editor)
        .bg(c.text.default)
        .child(
            gpui::svg()
                .path(IconName::NerveMark.path())
                .size(badge * 0.5)
                .text_color(c.surface.editor),
        )
}

/// The dot field: 1.375rem grid centred on the pane, fading out linearly to
/// nothing at 60% of the farthest-corner radius.
fn paint_dots(bounds: Bounds<Pixels>, color: gpui::Hsla, window: &mut Window) {
    let step = f32::from(window.rem_size()) * DOT_STEP;
    let center = bounds.center();
    let half_w = f32::from(bounds.size.width) / 2.;
    let half_h = f32::from(bounds.size.height) / 2.;
    let reach = half_w.hypot(half_h) * DOT_REACH;
    let n = (reach / step).ceil() as i32;
    let dot = px(2.);
    for iy in -n..=n {
        for ix in -n..=n {
            let (dx, dy) = (step * ix as f32, step * iy as f32);
            let distance = dx.hypot(dy);
            if distance >= reach || dx.abs() > half_w || dy.abs() > half_h {
                continue;
            }
            let alpha = 1. - distance / reach;
            window.paint_quad(
                fill(
                    Bounds::centered_at(center + gpui::point(px(dx), px(dy)), size(dot, dot)),
                    color.opacity(alpha),
                )
                .corner_radii(dot / 2.),
            );
        }
    }
}

// ---------- project avatar ----------

#[derive(Clone)]
enum IconState {
    Loading,
    Ready(Arc<Image>),
    /// No icon, or it did not load: the monogram stands in.
    Missing,
}

#[derive(Default)]
struct ProjectIcons(HashMap<String, IconState>);

impl Global for ProjectIcons {}

fn image_format(mime: &str) -> Option<ImageFormat> {
    Some(match mime.split(';').next()?.trim() {
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        "image/svg+xml" => ImageFormat::Svg,
        _ => return None,
    })
}

/// The project's icon, fetched once per session from
/// `GET /api/projects/{id}/icon?v=2` on a background thread.
fn project_icon(project_id: &str, cx: &mut App) -> IconState {
    if let Some(icon) = cx.default_global::<ProjectIcons>().0.get(project_id) {
        return icon.clone();
    }
    let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
        return IconState::Missing;
    };
    cx.default_global::<ProjectIcons>()
        .0
        .insert(project_id.to_string(), IconState::Loading);
    let id = project_id.to_string();
    let target = access.target.clone();
    let fetch_id = id.clone();
    let task = cx
        .background_spawn(async move { nerve_client::get_project_icon(&target, &fetch_id).await });
    cx.spawn(async move |cx| {
        let icon = match task.await {
            Ok(Some((bytes, mime))) => match image_format(&mime) {
                Some(format) => IconState::Ready(Arc::new(Image::from_bytes(format, bytes))),
                None => IconState::Missing,
            },
            _ => IconState::Missing,
        };
        cx.update(|cx| {
            cx.default_global::<ProjectIcons>().0.insert(id, icon);
            cx.refresh_windows();
        });
    })
    .detach();
    IconState::Loading
}

/// The first letter or digit, uppercased.
pub fn monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_string())
}

/// A project's tile: its icon image, or its monogram while that loads or
/// when there is none.
#[derive(IntoElement)]
pub struct ProjectAvatar {
    project_id: String,
    name: String,
    size: gpui::Rems,
}

impl ProjectAvatar {
    pub fn new(project_id: impl Into<String>, name: impl Into<String>, size: gpui::Rems) -> Self {
        Self {
            project_id: project_id.into(),
            name: name.into(),
            size,
        }
    }
}

impl RenderOnce for ProjectAvatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let radius = rems((self.size.0 * 0.25).min(0.75));
        let tile = div()
            .flex_none()
            .size(self.size)
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(radius)
            .border_1()
            .border_color(c.border.variant)
            .bg(c.element.background)
            .shadow_sm();
        match project_icon(&self.project_id, cx) {
            IconState::Ready(image) => {
                tile.child(
                    // The tile's clip is rectangular, so the image rounds itself.
                    img(image)
                        .size_full()
                        .rounded(radius)
                        .object_fit(ObjectFit::Cover),
                )
            }
            _ => tile
                .text_color(c.text.muted)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(self.size * 0.54)
                .child(monogram(&self.name)),
        }
    }
}

#[cfg(test)]
#[path = "tests/launchpad.rs"]
mod tests;
