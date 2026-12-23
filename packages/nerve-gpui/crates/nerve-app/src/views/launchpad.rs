//! The centre's empty states, as the web app's `ConversationSignal`: a hero
//! (project avatar with the Nerve badge, name, headline) over a faint dot
//! field. The launchpad (no tab open) adds starter buttons; a draft tab shows
//! the shorter "The cursor is yours." hero above its composer.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FocusHandle, FontWeight, Global, Image,
    ImageFormat, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, Render,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window,
    canvas, div, fill, img, px, rems, size,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::attention::entries::{project_review, review_reminder};
use crate::composer::state::ComposerState;
use crate::hub::{DaemonAccess, Hub};
use crate::settings_target::SettingsTarget;

/// The starters offered on the launchpad: profile, label, icon and the line
/// shown under the buttons (the web's `conversation-starters.ts`).
const STARTERS: [Starter; 4] = [
    Starter {
        profile: "coding",
        label: "Coding",
        icon: IconName::Code,
        tagline: "For everyday work: features, fixes and refactors.",
    },
    Starter {
        profile: "planning",
        label: "Planning",
        icon: IconName::Route,
        tagline: "For bigger changes you want to think through before building.",
    },
    Starter {
        profile: "lead",
        label: "Lead",
        icon: IconName::Network,
        tagline: "For large efforts a team of agents can split and verify.",
    },
    Starter {
        profile: "forge",
        label: "Forge",
        icon: IconName::Hammer,
        tagline: "For making Nerve fit your workflow: skills, extensions, profiles.",
    },
];

struct Starter {
    profile: &'static str,
    label: &'static str,
    icon: IconName,
    tagline: &'static str,
}

/// The launchpad's fallback when the daemon names no default profile.
const FALLBACK_PROFILE: &str = "coding";
/// The web's `@min-[32rem]` container query: four starters per row from here.
const WIDE_PANE: f32 = 38.;
/// Dot spacing (`1.375rem`) and how far the field reaches (60% of the
/// farthest-corner radius).
const DOT_STEP: f32 = 1.375;
const DOT_REACH: f32 = 0.6;

pub type StartHandler = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

pub struct Launchpad {
    hub: Entity<Hub>,
    state: Entity<ComposerState>,
    on_start: StartHandler,
    handles: Vec<FocusHandle>,
    hovered: Option<usize>,
    /// The pane's width as last painted.
    width: Pixels,
    _subscriptions: Vec<gpui::Subscription>,
}

impl Launchpad {
    /// `on_start` opens a draft (with the starter's profile) and focuses its
    /// composer.
    pub fn new(
        hub: Entity<Hub>,
        state: Entity<ComposerState>,
        on_start: StartHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let handles: Vec<FocusHandle> = STARTERS.iter().map(|_| cx.focus_handle()).collect();
        let mut subscriptions = vec![
            cx.observe(&hub.read(cx).index.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).open.clone(), |_, _, cx| cx.notify()),
            cx.observe(&hub.read(cx).attention.clone(), |_, _, cx| cx.notify()),
        ];
        subscriptions.push(cx.observe(&state, |_, _, cx| cx.notify()));
        for handle in &handles {
            subscriptions.push(cx.on_focus(handle, window, |_, _, cx| cx.notify()));
            subscriptions.push(cx.on_blur(handle, window, |_, _, cx| cx.notify()));
        }
        Self {
            hub,
            state,
            on_start,
            handles,
            hovered: None,
            width: px(0.),
            _subscriptions: subscriptions,
        }
    }

    /// Starters for the project: all of them until its profiles load, then
    /// those that are usable as a lead here.
    fn starters(&self, project_id: &str, cx: &App) -> Vec<usize> {
        let profiles = self.state.read(cx).profiles(project_id);
        STARTERS
            .iter()
            .enumerate()
            .filter(|(_, starter)| {
                profiles.is_empty()
                    || profiles
                        .iter()
                        .any(|p| p.name == starter.profile && p.usable_by_lead && p.applicable)
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    fn starter_button(
        &self,
        ix: usize,
        is_default: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let starter = &STARTERS[ix];
        let on_start = self.on_start.clone();
        let profile = starter.profile.to_string();
        let handle = self.handles[ix].clone();
        let name = if is_default {
            format!("{} (default)", starter.label)
        } else {
            starter.label.to_string()
        };
        let (hover_bg, hover_border, focus) = (c.ghost.hover, c.border.selected, c.border.focused);
        let _ = window;
        h_flex()
            .id(SharedString::from(format!("starter-{}", starter.profile)))
            .role(Role::Button)
            .aria_label(name)
            .track_focus(&handle)
            .tab_index(0)
            .w(rems(8.5))
            .h(rems(2.25))
            .gap_2()
            .pl_1p5()
            .pr_3()
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.card)
            .shadow_sm()
            .text_role(TextRole::Ui)
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.text.default)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg).border_color(hover_border))
            .focus_visible(move |s| s.border_color(focus))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hovered = Some(ix);
                } else if this.hovered == Some(ix) {
                    this.hovered = None;
                }
                cx.notify();
            }))
            .on_click(move |_, window, cx| on_start(Some(profile.clone()), window, cx))
            .child(
                div()
                    .flex_none()
                    .size(rems(1.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::LG)
                    .bg(c.surface.well)
                    .child(
                        Icon::new(starter.icon)
                            .size(IconSize::Medium)
                            .color(TextColor::Accent),
                    ),
            )
            .child(div().flex_1().text_left().child(starter.label))
            // Every button reserves the star, so a default arriving late
            // does not move anything.
            .child(
                div()
                    .flex_none()
                    .when(!is_default, |el| el.opacity(0.))
                    .child(
                        Icon::new(IconName::Star)
                            .size(IconSize::XSmall)
                            .color(TextColor::Accent),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Launchpad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        if let Some((id, _)) = &project {
            let id = id.clone();
            self.state.update(cx, |s, cx| s.ensure_project(&id, cx));
        }

        let mut starters = Vec::new();
        let mut tagline: Option<&'static str> = None;
        if launchpad && let Some((id, _)) = &project {
            let default = self
                .state
                .read(cx)
                .default_profile(id)
                .unwrap_or(FALLBACK_PROFILE)
                .to_string();
            let shown = self.starters(id, cx);
            let focused = shown
                .iter()
                .copied()
                .find(|&ix| self.handles[ix].is_focused(window));
            let default_ix = shown
                .iter()
                .copied()
                .find(|&ix| STARTERS[ix].profile == default);
            tagline = self
                .hovered
                .or(focused)
                .or(default_ix)
                .map(|ix| STARTERS[ix].tagline);
            let columns = if self.width == px(0.)
                || self.width >= rems(WIDE_PANE).to_pixels(window.rem_size())
            {
                4
            } else {
                2
            };
            for row in shown.chunks(columns) {
                let buttons: Vec<AnyElement> = row
                    .iter()
                    .map(|&ix| self.starter_button(ix, STARTERS[ix].profile == default, window, cx))
                    .collect();
                starters.push(h_flex().gap_2().justify_center().children(buttons));
            }
        }

        let (headline, message) = if launchpad {
            (
                "Let's give this repo a plot twist.",
                if project.is_some() {
                    "Pick how you want to work."
                } else {
                    "Bring a project. We'll bring the momentum."
                },
            )
        } else {
            (
                "The cursor is yours.",
                "Bring the question. Nerve will bring the map, the tools, and the follow-through.",
            )
        };
        let has_starters = !starters.is_empty();
        let c = cx.theme().colors.clone();
        let reminder = (!launchpad)
            .then(|| {
                project_id
                    .as_deref()
                    .and_then(|id| self.review_reminder(id, cx))
            })
            .flatten();
        let this = cx.entity().downgrade();
        let dots = c.border.default;

        div()
            .id("launchpad")
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                // Measures the pane and paints the dot field; it has no
                // hitbox, so it never takes the pointer.
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        paint_dots(bounds, dots, window);
                        let width = bounds.size.width;
                        let this = this.clone();
                        cx.defer(move |cx| {
                            this.update(cx, |this, cx| {
                                let wide = |w: Pixels| w == px(0.) || w >= px(WIDE_PANE * 16.);
                                if wide(this.width) != wide(width) {
                                    cx.notify();
                                }
                                this.width = width;
                            })
                            .ok();
                        });
                    },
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
                                    .when(has_starters, |el| {
                                        el.child(
                                            v_flex()
                                                .id("starters")
                                                .role(Role::Group)
                                                .aria_label("Start a conversation")
                                                .mt_5()
                                                .gap_2()
                                                .children(starters),
                                        )
                                        .child(
                                            div()
                                                .mt_3()
                                                .text_role(TextRole::Caption)
                                                .text_color(c.text.muted)
                                                .child(tagline.unwrap_or("\u{a0}")),
                                        )
                                    }),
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
    message: &'static str,
    c: &nerve_ui::theme::Colors,
) -> AnyElement {
    let avatar_size = if launchpad { rems(4.) } else { rems(3.5) };
    let message = div()
        .max_w(rems(24.))
        .text_role(TextRole::Ui)
        .line_height(rems(1.3125))
        .text_color(c.text.muted)
        .child(message);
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
            .child(
                div()
                    .mt_5()
                    .text_role(TextRole::Body)
                    .text_color(c.text.default)
                    .child(headline),
            )
            .child(div().mt_1().child(message))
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
                .child(div().mt_2().child(message))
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
