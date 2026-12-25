//! The title bar, after the Electron app's: the Nerve mark, the projects
//! popover, quick project tabs, then (right) the dev-slot badge,
//! notifications and the window controls. Everything else is a drag region.
//!
//! Window controls follow the platform: macOS keeps its native traffic
//! lights (centred in the bar, with room left for them), Windows gets
//! caption buttons the system hit-tests (so Snap Layouts work), and Linux
//! with client-side decorations gets round buttons placed by the desktop's
//! button layout (`gtk-decoration-layout`).

use crate::shell::drop_to_open;
use gpui::ExternalPaths;
use std::path::PathBuf;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Decorations, Entity, Focusable,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, PathPromptOptions,
    Pixels, Point, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    WindowButton, WindowButtonLayout, WindowControlArea, div, px, rems, svg,
};
use nerve_ui::components::{Picker, PickerEvent, PickerGlyph, PickerItem, PickerSection};
use nerve_ui::prelude::*;
use nerve_ui::style::TITLE_BAR_HEIGHT;
use nerve_ui::window_frame::FrameGeometry;

use super::folder_dialog::FolderDialog;
use super::workspace::{MenuKind, Workspace};
use crate::actions::hint;
use crate::actions::{NewConversationFromProject, OpenFolder};
use crate::activity::Indicator;
use crate::files::local::daemon_is_local;
use crate::projects::{ProjectItem, project_key, quick_items, tilde_path};
use crate::settings_target::SettingsTarget;
use crate::tabs::TabKey;
use crate::views::launchpad::ProjectAvatar;

/// The prefix of the picker row that opens a typed path.
const OPEN_PATH: &str = "open-path:";

/// How many recent projects get a tab at this window width.
fn quick_limit(window: &Window) -> usize {
    let width = f32::from(window.viewport_size().width) / f32::from(window.rem_size());
    if width < 45. {
        1
    } else if width < 64. {
        2
    } else {
        5
    }
}

/// The glyph a project shows in the picker (none when quiet).
fn picker_glyph(indicator: Indicator) -> Option<PickerGlyph> {
    Some(match indicator {
        Indicator::NeedsUser => PickerGlyph::Icon(IconName::Bell, Tone::Warning.into()),
        Indicator::Error => PickerGlyph::Icon(IconName::TriangleAlert, Tone::Destructive.into()),
        Indicator::Aborted => PickerGlyph::Icon(IconName::CircleDot, Tone::Destructive.into()),
        Indicator::Running => PickerGlyph::PulseDot(Tone::Info),
        Indicator::AwaitingAsync => PickerGlyph::Dot(Tone::Info),
        Indicator::ResultReady => PickerGlyph::Dot(Tone::Success),
        Indicator::Completed | Indicator::Idle => return None,
    })
}

/// A typed path the picker can open: absolute or `~`.
fn typed_path(query: &str, home: Option<&str>) -> Option<String> {
    let query = query.trim();
    if query.starts_with('/') {
        Some(query.to_string())
    } else if let (Some(rest), Some(home)) = (query.strip_prefix('~'), home) {
        Some(format!("{home}{rest}"))
    } else {
        None
    }
}

/// `dev N` when the daemon home is a repo dev slot (`data/storage-N`).
pub(crate) fn dev_slot(home: &std::path::Path) -> Option<u32> {
    let name = home.file_name()?.to_str()?;
    let parent = home.parent()?.file_name()?.to_str()?;
    (parent == "data")
        .then(|| name.strip_prefix("storage-")?.parse().ok())
        .flatten()
}

impl Workspace {
    pub(super) fn new_projects_picker(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Picker> {
        let this = cx.entity().downgrade();
        let count = cx.entity().downgrade();
        let picker = cx.new(|cx| {
            Picker::new("projects", PickerMode::Single, window, cx)
                .title("Projects")
                .header_actions(move |_, cx| {
                    let n = count
                        .upgrade()
                        .map(|w| w.read(cx).hub.read(cx).index.read(cx).items(cx).len())
                        .unwrap_or(0);
                    div()
                        .pr_1p5()
                        .child(
                            Label::new(n.to_string())
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        )
                        .into_any_element()
                })
                .searchable("Search projects or type a path", window, cx)
                .width(rems(22.))
                .max_list_height(rems(24.))
                .empty_text("No projects match your search.")
                .footer(move |_, cx| {
                    let this = this.clone();
                    let open_key = hint(&OpenFolder, cx);
                    h_flex()
                        .child(
                            Button::new("projects-open-folder", "Open folder")
                                .icon(IconName::FolderOpen)
                                .size(ControlSize::Small)
                                .tooltip("Open folder", open_key.clone())
                                .on_click(move |_, window, cx| {
                                    let _ =
                                        this.update(cx, |w, cx| w.prompt_open_folder(window, cx));
                                }),
                        )
                        .into_any_element()
                })
        });
        cx.subscribe_in(&picker, window, Self::on_projects_event)
            .detach();
        picker
    }

    fn on_projects_event(
        &mut self,
        _: &Entity<Picker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PickerEvent::Confirm(id) => {
                let id = id.to_string();
                self.hub
                    .update(cx, |s, cx| match id.strip_prefix(OPEN_PATH) {
                        Some(path) => s.open_folder(path.to_string(), cx),
                        None => s.select_project(id, cx),
                    });
            }
            PickerEvent::Dismiss => self.close_projects(window, cx),
            PickerEvent::QueryChanged(query) => {
                self.project_query = query.clone();
                self.refresh_project_sections(cx);
            }
            _ => {}
        }
    }

    pub(super) fn toggle_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.projects_open {
            self.close_projects(window, cx);
            return;
        }
        self.projects_open = true;
        self.project_query.clear();
        self.refresh_project_sections(cx);
        self.projects_picker.update(cx, |p, cx| p.reset(cx));
        self.projects_picker.update(cx, |p, cx| p.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.projects_open {
            self.projects_open = false;
            window.focus(&self.composer.focus_handle(cx), cx);
            cx.notify();
        }
    }

    /// The picker's rows: an "Open <path>" row for a typed path, then every
    /// project with its activity, or its path when quiet.
    pub(super) fn refresh_project_sections(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let home = hub.index.read(cx).home().map(str::to_string);
        let selected = hub
            .selected_project(cx)
            .and_then(|id| hub.project(id, cx))
            .map(|p| project_key(&p.directory));
        let rows: Vec<PickerItem> = hub
            .index
            .read(cx)
            .items(cx)
            .into_iter()
            .map(|item| {
                let (avatar_id, avatar_name) = (item.project.id.clone(), item.project.name.clone());
                let mut row = PickerItem::new(item.project.id.clone(), item.project.name.clone())
                    .monogram(monogram(&item.project.name))
                    .tile(move |size, _| {
                        ProjectAvatar::new(avatar_id.clone(), avatar_name.clone(), size)
                            .into_any_element()
                    })
                    .keyword(item.project.directory.clone())
                    .checked(selected.as_deref() == Some(item.key.as_str()));
                if let Some(glyph) = picker_glyph(item.indicator) {
                    row = row.glyph(glyph);
                }
                if item.indicator.needs_attention() {
                    row.description(item.indicator.label()).description_color(
                        if item.indicator == Indicator::NeedsUser {
                            Tone::Warning
                        } else {
                            Tone::Destructive
                        },
                    )
                } else {
                    row.description(tilde_path(&item.project.directory, home.as_deref()))
                        .description_mono()
                }
            })
            .collect();
        let mut sections = Vec::new();
        if let Some(path) = typed_path(&self.project_query, home.as_deref()) {
            sections.push(PickerSection::new(
                Some("Open"),
                vec![
                    PickerItem::new(format!("{OPEN_PATH}{path}"), format!("Open {path}"))
                        .icon(IconName::FolderOpen)
                        .keyword(self.project_query.clone()),
                ],
            ));
        }
        sections.push(PickerSection::new(None::<SharedString>, rows));
        self.projects_picker
            .update(cx, |p, cx| p.set_sections(sections, cx));
    }

    /// Asks for a folder on the daemon's machine and opens it: with the
    /// system's dialog when that is this one.
    pub fn prompt_open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_projects(window, cx);
        if !daemon_is_local() {
            FolderDialog::open(self.hub.clone(), window, cx);
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open folder".into()),
        });
        let hub = self.hub.clone();
        cx.spawn(async move |_, cx| {
            let picked: Option<PathBuf> = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    hub.update(cx, |s, cx| {
                        s.fail("Could not open the folder dialog", e, cx);
                    });
                    None
                }
                _ => None,
            };
            if let Some(path) = picked {
                hub.update(cx, |s, cx| {
                    s.open_folder(path.to_string_lossy().into_owned(), cx)
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// The top strip; its top corners follow the window frame's.
    pub(super) fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let corners = FrameGeometry::of(window).content_radius();
        let c = cx.theme().colors.clone();
        let hub = self.hub.read(cx);
        let items = hub.index.read(cx).items(cx);
        let active_key = hub
            .selected_project(cx)
            .and_then(|id| hub.project(id, cx))
            .map(|p| project_key(&p.directory));
        let quick = quick_items(&items, active_key.as_deref(), quick_limit(window));
        let slot = hub.daemon.home().and_then(dev_slot);
        let controls = Controls::of(window, cx);

        let mark = div()
            .flex_none()
            .size(rems(1.))
            .mx_1()
            .flex()
            .items_center()
            .justify_center()
            .rounded(nerve_ui::style::radius::SM)
            .bg(c.text.default)
            .child(
                svg()
                    .path(IconName::NerveMark.path())
                    .size(rems(0.625))
                    .text_color(c.surface.chrome),
            );

        let projects =
            Popover::new(
                "projects-popover",
                IconButton::new("projects-button", IconName::LayoutGrid, "Switch project")
                    .tooltip(hint(&NewConversationFromProject, cx))
                    .selected(self.projects_open)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.toggle_projects(window, cx)
                    })),
            )
            .placement(PopoverPlacement::BelowStart)
            .when(self.projects_open, |p| {
                p.content(self.projects_picker.clone())
            })
            .on_dismiss({
                let this = cx.entity().downgrade();
                move |window, cx| {
                    let _ = this.update(cx, |w, cx| w.close_projects(window, cx));
                }
            });

        let tabs = h_flex()
            .id("project-tabs")
            .role(Role::TabList)
            .aria_label("Projects")
            .min_w_0()
            .gap_0p5()
            .overflow_hidden()
            .children(quick.iter().map(|item| {
                self.project_tab(item, active_key.as_deref() == Some(item.key.as_str()), cx)
            }));

        let drag = div()
            .id("title-drag")
            .h_full()
            .flex_1()
            .min_w(rems(2.))
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |e: &MouseDownEvent, window, _| {
                if e.click_count >= 2 {
                    if cfg!(target_os = "macos") {
                        // Honours the system's double-click setting.
                        window.titlebar_double_click();
                    } else {
                        window.zoom_window();
                    }
                } else {
                    window.start_window_move();
                }
            })
            .when(matches!(controls, Controls::Linux(_)), |el| {
                el.on_mouse_down(MouseButton::Right, |e: &MouseDownEvent, window, _| {
                    window.show_window_menu(e.position)
                })
            });
        let divider = || div().mx_0p5().h(rems(1.25)).w(px(1.)).bg(c.border.default);
        let (leading, trailing) = match &controls {
            Controls::Linux(layout) => (
                linux_controls("leading", &layout.left, window, cx),
                linux_controls("trailing", &layout.right, window, cx),
            ),
            Controls::Windows => (None, Some(windows_controls(window, cx))),
            Controls::Native => (None, None),
        };

        let drop_zone = crate::files::local::daemon_is_local();
        let drop_tint = c.element.hover;
        h_flex()
            .id("title-bar")
            // A folder dropped here opens as a project.
            .when(drop_zone, |el| {
                el.drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_tint))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                        let hub = this.hub.clone();
                        drop_to_open::present(hub, paths.paths().to_vec(), window, cx);
                    }))
            })
            .w_full()
            .flex_none()
            .h(TITLE_BAR_HEIGHT)
            .pl(traffic_light_room(window).unwrap_or(rems(0.5).into()))
            .pr_2()
            .gap_1()
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .bg(c.surface.chrome)
            .border_b_1()
            .border_color(c.border.default)
            .when_some(leading, |el, controls| el.child(controls).child(divider()))
            .child(mark)
            .child(projects)
            .child(tabs)
            .child(drag)
            .when_some(slot, |el, slot| {
                el.child(
                    div()
                        .id("dev-slot")
                        .role(Role::Image)
                        .aria_label(format!("Development instance, slot {slot}"))
                        .flex_none()
                        .px_1p5()
                        .rounded(nerve_ui::style::radius::SM)
                        .bg(c.warning.fg)
                        .text_color(c.surface.chrome)
                        .text_role(TextRole::Caption)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!("DEV {slot}")),
                )
            })
            .child(self.notifications.clone())
            .when(self.application_logs(cx), |el| {
                el.child(
                    IconButton::new("logs-button", IconName::TextAlignStart, "Application logs")
                        .selected(matches!(
                            self.hub.read(cx).tabs(cx).active(),
                            Some(TabKey::Logs)
                        ))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.hub.update(cx, |hub, cx| hub.open_logs(cx))
                        })),
                )
            })
            .child(
                IconButton::new("settings-button", IconName::Settings, "Settings")
                    .selected(matches!(
                        self.hub.read(cx).tabs(cx).active(),
                        Some(TabKey::Settings(_))
                    ))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.hub.update(cx, |hub, cx| {
                            hub.open_settings(SettingsTarget::page(""), cx)
                        })
                    })),
            )
            .when_some(trailing, |el, controls| el.child(divider()).child(controls))
            .into_any_element()
    }

    /// A quick project tab: activity glyph and label; the active one is
    /// raised, the rest muted until hovered.
    /// The server keeps application logs and they are turned on.
    fn application_logs(&self, cx: &App) -> bool {
        let connection = self.hub.read(cx).connection.read(cx);
        (connection.status()).is_some_and(|status| status.capabilities.application_logs)
    }

    fn project_tab(&self, item: &ProjectItem, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let id = item.project.id.clone();
        let menu_id = id.clone();
        let status = (!item.indicator.is_quiet()).then(|| item.indicator.label());
        let name = match status {
            Some(status) => format!("{}: {status}", item.label),
            None => item.label.clone(),
        };
        let hover_bg = c.ghost.hover;
        let hover_fg = c.text.default;
        h_flex()
            .id(SharedString::from(format!("project-tab-{id}")))
            .role(Role::Tab)
            .aria_label(name)
            .aria_selected(active)
            .tab_index(0)
            .flex_none()
            .min_w_0()
            .max_w(rems(14.))
            .h(ControlSize::Medium.height())
            .px_2()
            .gap_1p5()
            .rounded(nerve_ui::style::radius::MD)
            .cursor_pointer()
            .text_role(TextRole::Ui)
            .focus_visible(|s| s.border_1().border_color(c.border.focused))
            .map(|el| {
                if active {
                    el.bg(c.ghost.active).text_color(c.text.default)
                } else {
                    el.text_color(c.text.muted)
                        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                }
            })
            .when(!item.indicator.is_quiet(), |el| {
                el.child(item.indicator.glyph())
            })
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(item.label.clone()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let id = id.clone();
                this.hub.update(cx, |s, cx| s.select_project(id, cx));
            }))
            .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, window, cx| {
                this.open_menu(MenuKind::Project(menu_id.clone()), *at, window, cx)
            }))
            .into_any_element()
    }
}

/// The project's initial for its tile.
fn monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

/// Which window controls the title bar draws.
enum Controls {
    /// The platform draws them (macOS traffic lights, server-side
    /// decorations on Linux).
    Native,
    /// Caption buttons the system hit-tests.
    Windows,
    /// Client-side decorations: the desktop's button layout.
    Linux(WindowButtonLayout),
}

impl Controls {
    fn of(window: &Window, cx: &App) -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos")
            || matches!(window.window_decorations(), Decorations::Server)
        {
            Self::Native
        } else {
            Self::Linux(cx.button_layout().unwrap_or(WindowButtonLayout {
                left: [None; 3],
                right: [
                    Some(WindowButton::Minimize),
                    Some(WindowButton::Maximize),
                    Some(WindowButton::Close),
                ],
            }))
        }
    }
}

/// The native traffic lights' size and spacing (macOS).
const TRAFFIC_LIGHT_SIZE: f32 = 14.;
const TRAFFIC_LIGHT_X: f32 = 14.;
/// From the window's left edge to past the third light, plus a gap.
const TRAFFIC_LIGHT_ROOM: f32 = 80.;

/// The traffic lights' top offset that centres them in the title bar.
pub(crate) fn traffic_light_y(rem_size: Pixels) -> f32 {
    let height = f32::from(TITLE_BAR_HEIGHT.to_pixels(rem_size));
    ((height - TRAFFIC_LIGHT_SIZE) / 2.).round()
}

/// The traffic lights' initial position, before the first render.
pub(crate) fn initial_traffic_light_position(rem_size: Pixels) -> gpui::Point<Pixels> {
    gpui::point(px(TRAFFIC_LIGHT_X), px(traffic_light_y(rem_size)))
}

/// macOS: centres the native traffic lights in the title bar (its height
/// follows the UI zoom) and returns the room to leave for them; none in
/// fullscreen, where they hide. `None` elsewhere.
fn traffic_light_room(window: &Window) -> Option<gpui::DefiniteLength> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        thread_local!(static PLACED_AT: std::cell::Cell<f32> = const { std::cell::Cell::new(-1.) });
        let y = traffic_light_y(window.rem_size());
        if PLACED_AT.replace(y) != y {
            window.set_traffic_light_position(gpui::point(px(TRAFFIC_LIGHT_X), px(y)));
        }
    }
    let room = if window.is_fullscreen() {
        rems(0.5).into()
    } else {
        px(TRAFFIC_LIGHT_ROOM).into()
    };
    Some(room)
}

/// A control's accessible name.
fn control_label(button: WindowButton, maximized: bool) -> &'static str {
    match button {
        WindowButton::Minimize => "Minimize",
        WindowButton::Maximize if maximized => "Restore",
        WindowButton::Maximize => "Maximize",
        WindowButton::Close => "Close",
    }
}

/// Linux: one side's buttons from the desktop's layout, as round buttons
/// whose inner disc fills on hover (the Electron app's Linux controls).
/// Buttons the compositor cannot honour are left out.
fn linux_controls(
    side: &'static str,
    buttons: &[Option<WindowButton>],
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    let supported = window.window_controls();
    let buttons: Vec<WindowButton> = buttons
        .iter()
        .flatten()
        .copied()
        .filter(|b| match b {
            WindowButton::Minimize => supported.minimize,
            WindowButton::Maximize => supported.maximize,
            WindowButton::Close => true,
        })
        .collect();
    if buttons.is_empty() {
        return None;
    }
    let c = cx.theme().colors.clone();
    let maximized = window.is_maximized();
    let control = |button: WindowButton| {
        let id = button.id();
        let group = SharedString::from(format!("{id}-group"));
        let (icon, icon_size) = match button {
            WindowButton::Minimize => (IconName::ChevronDown, rems(0.875)),
            WindowButton::Maximize if maximized => (IconName::Diamond, rems(0.625)),
            WindowButton::Maximize => (IconName::ChevronUp, rems(0.875)),
            WindowButton::Close => (IconName::X, rems(0.875)),
        };
        let (fill, on_fill) = match button {
            WindowButton::Close => (c.destructive.background, c.destructive.fg),
            _ => (c.text.default, c.surface.chrome),
        };
        div()
            .id(id)
            .group(group.clone())
            .role(Role::Button)
            .aria_label(control_label(button, maximized))
            .size(rems(1.75))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(
                div()
                    .size(rems(1.125))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .group_hover(group.clone(), move |s| s.bg(fill))
                    .child(
                        svg()
                            .path(icon.path())
                            .size(icon_size)
                            .text_color(c.text.muted)
                            .group_hover(group, move |s| s.text_color(on_fill)),
                    ),
            )
            .on_click(move |_, window, cx| match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                // Not `remove_window`, which skips the close guards.
                WindowButton::Close => crate::shell::workspace::request_quit(cx),
            })
    };
    Some(
        h_flex()
            .id(side)
            .flex_none()
            .gap_0p5()
            .children(buttons.into_iter().map(control))
            .into_any_element(),
    )
}

/// Windows: minimize, maximize/restore and close as ghost circles (the
/// Electron app's Windows controls). They are caption areas: the system
/// hit-tests and runs them, which also brings up Snap Layouts on hover.
fn windows_controls(window: &Window, cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let maximized = window.is_maximized();
    let control = |button: WindowButton| -> Stateful<gpui::Div> {
        let id = button.id();
        let group = SharedString::from(format!("{id}-group"));
        let (icon, icon_size, area) = match button {
            WindowButton::Minimize => (IconName::Minus, rems(0.875), WindowControlArea::Min),
            WindowButton::Maximize if maximized => {
                (IconName::Copy, rems(0.75), WindowControlArea::Max)
            }
            WindowButton::Maximize => (IconName::Square, rems(0.75), WindowControlArea::Max),
            WindowButton::Close => (IconName::X, rems(0.875), WindowControlArea::Close),
        };
        let (hover_bg, hover_fg) = match button {
            WindowButton::Close => (c.solid.destructive, c.solid.on_destructive),
            _ => (c.ghost.hover, c.text.default),
        };
        div()
            .id(id)
            .group(group.clone())
            .role(Role::Button)
            .aria_label(control_label(button, maximized))
            .window_control_area(area)
            .size(rems(1.75))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(hover_bg))
            .child(
                svg()
                    .path(icon.path())
                    .size(icon_size)
                    .text_color(c.text.muted)
                    .group_hover(group, move |s| s.text_color(hover_fg)),
            )
    };
    h_flex()
        .id("window-controls")
        .flex_none()
        .gap_0p5()
        .child(control(WindowButton::Minimize))
        .child(control(WindowButton::Maximize))
        .child(control(WindowButton::Close))
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/title_bar.rs"]
mod tests;
