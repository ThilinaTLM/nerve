//! The title bar, after the Electron app's: the Nerve mark, the projects
//! popover, quick project tabs, then (right) the dev-slot badge,
//! notifications and the window controls. Everything else is a drag region.

use std::path::PathBuf;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Decorations, Entity, Focusable,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, PathPromptOptions,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, div, px,
    rems, svg,
};
use nerve_ui::components::{Picker, PickerEvent, PickerGlyph, PickerItem, PickerSection};
use nerve_ui::prelude::*;
use nerve_ui::style::TITLE_BAR_HEIGHT;

use super::workspace::{MenuKind, Workspace};
use crate::activity::Indicator;
use crate::projects::{ProjectItem, project_key, quick_items, tilde_path};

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
        Indicator::Running => PickerGlyph::Spinner(Tone::Info.into()),
        Indicator::AwaitingAsync => PickerGlyph::Dot(Tone::Info),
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
fn dev_slot(home: &std::path::Path) -> Option<u32> {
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
                        .map(|w| w.read(cx).store.read(cx).project_items().len())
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
                .footer(move |_, _| {
                    let this = this.clone();
                    h_flex()
                        .child(
                            Button::new("projects-open-folder", "Open folder…")
                                .icon(IconName::FolderOpen)
                                .size(ControlSize::Small)
                                .on_click(move |_, _, cx| {
                                    let _ = this.update(cx, |w, cx| w.prompt_open_folder(cx));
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
                self.store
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
        let store = self.store.read(cx);
        let home = store.home.clone();
        let selected = store
            .selected_project
            .as_deref()
            .and_then(|id| store.project(id))
            .map(|p| project_key(&p.directory));
        let rows: Vec<PickerItem> = store
            .project_items()
            .into_iter()
            .map(|item| {
                let mut row = PickerItem::new(item.project.id.clone(), item.project.name.clone())
                    .monogram(monogram(&item.project.name))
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

    /// Opens the system folder dialog and opens the chosen folder.
    pub(super) fn prompt_open_folder(&mut self, cx: &mut Context<Self>) {
        self.projects_open = false;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open folder".into()),
        });
        let store = self.store.clone();
        cx.spawn(async move |_, cx| {
            let picked: Option<PathBuf> = match paths.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    store.update(cx, |s, cx| {
                        s.error = Some(format!("Could not open the folder dialog: {e}"));
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            if let Some(path) = picked {
                store.update(cx, |s, cx| {
                    s.open_folder(path.to_string_lossy().into_owned(), cx)
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let items = store.project_items();
        let active_key = store
            .selected_project
            .as_deref()
            .and_then(|id| store.project(id))
            .map(|p| project_key(&p.directory));
        let quick = quick_items(&items, active_key.as_deref(), quick_limit(window));
        let slot = dev_slot(&store.daemon.home);
        let csd = matches!(window.window_decorations(), Decorations::Client { .. });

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
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            });

        h_flex()
            .id("title-bar")
            .flex_none()
            .h(TITLE_BAR_HEIGHT)
            .pl_2()
            .pr_1()
            .gap_1()
            .bg(c.surface.chrome)
            .border_b_1()
            .border_color(c.border.default)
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
            .when(csd, |el| {
                el.child(div().mx_0p5().h(rems(1.125)).w(px(1.)).bg(c.border.default))
                    .child(window_controls(window, cx))
            })
            .into_any_element()
    }

    /// A quick project tab: activity glyph and label; the active one is
    /// raised, the rest muted until hovered.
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
                this.store.update(cx, |s, cx| s.select_project(id, cx));
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.open_menu(MenuKind::Project(menu_id.clone()), e.position, cx)
                }),
            )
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

/// Minimize, maximize/restore and close, as round buttons whose inner disc
/// fills on hover (the Electron app's Linux controls).
fn window_controls(window: &Window, cx: &mut Context<Workspace>) -> impl IntoElement {
    let c = cx.theme().colors.clone();
    let maximized = window.is_maximized();
    let control = |id: &'static str, icon: IconName, name: &'static str, danger: bool| {
        let group = SharedString::from(format!("{id}-group"));
        let (fill, on_fill) = if danger {
            (c.solid.destructive, c.solid.on_destructive)
        } else {
            (c.text.default, c.surface.chrome)
        };
        let muted = c.text.muted;
        div()
            .id(id)
            .group(group.clone())
            .role(Role::Button)
            .aria_label(name)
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
                            .size(if icon == IconName::Diamond {
                                rems(0.625)
                            } else {
                                rems(0.875)
                            })
                            .text_color(muted)
                            .group_hover(group, move |s| s.text_color(on_fill)),
                    ),
            )
    };
    h_flex()
        .flex_none()
        .gap_0p5()
        .child(
            control("window-minimize", IconName::ChevronDown, "Minimize", false)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            control(
                "window-maximize",
                if maximized {
                    IconName::Diamond
                } else {
                    IconName::ChevronUp
                },
                if maximized { "Restore" } else { "Maximize" },
                false,
            )
            .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            control("window-close", IconName::X, "Close", true)
                .on_click(|_, window, _| window.remove_window()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_dev_slots_and_typed_paths() {
        assert_eq!(
            dev_slot(std::path::Path::new("/r/nerve/data/storage-8")),
            Some(8)
        );
        assert_eq!(dev_slot(std::path::Path::new("/home/me/.nerve")), None);
        assert_eq!(
            typed_path("~/src", Some("/home/me")).as_deref(),
            Some("/home/me/src")
        );
        assert_eq!(typed_path("/tmp/x ", None).as_deref(), Some("/tmp/x"));
        assert_eq!(typed_path("nerve", Some("/home/me")), None);
    }
}
