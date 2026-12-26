use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Decorations, FontWeight, KeyBinding, MouseButton,
    Render, Role, SharedString, TitlebarOptions, Window, WindowBounds, WindowDecorations,
    WindowOptions, actions, div, px, rems, size,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{FONT_SANS, radius};
use nerve_ui::{Assets, Theme, ThemeId, phone, set_theme};

use crate::frame::{self, dock_width, narrow_width};
use crate::selection::{self, ALL, Selection, Size};
use crate::{Mock, Scene, Slot};

actions!(lab, [Quit, FocusNext, FocusPrevious]);

/// Room for the toolbar above the stage: one row, or the rows it wraps to.
const TOOLBAR: f32 = 41.;
const TOOLBAR_PHONE: f32 = 93.;

/// Opens the lab on `mock` with the program's arguments and runs until the
/// window closes.
pub fn run(mock: Mock) -> Result<()> {
    nerve_ui::init_text_rendering_env();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args = selection::parse(std::env::args().skip(1), &mock)?;
    if let Some(file) = &args.file {
        selection::write(file, &args.selection);
    }
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(error) = nerve_ui::load_fonts(cx) {
                log::error!("loading fonts: {error:#}");
            }
            cx.set_global(Theme::new(args.selection.theme()));
            bind_keys(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, window_size(args.selection.size), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("Nerve Lab: {}", mock.title).into()),
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Server),
                ..Default::default()
            };
            cx.open_window(options, |_, cx| {
                cx.new(|_| Lab::new(mock, args.selection, args.file))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}

fn bind_keys(cx: &mut App) {
    nerve_ui::text_area::bind_keys(cx);
    nerve_ui::prelude::bind_modal_keys(cx);
    nerve_ui::components::tree::bind_keys(cx);
    nerve_ui::code_editor::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new(nerve_ui::secondary!("q"), Quit, None),
        KeyBinding::new("tab", FocusNext, Some("Lab")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Lab")),
    ]);
}

fn window_size(chosen: Size) -> gpui::Size<gpui::Pixels> {
    let (width, height) = chosen.stage();
    let toolbar = if chosen == Size::Phone {
        TOOLBAR_PHONE
    } else {
        TOOLBAR
    };
    size(px(width), px(height + toolbar))
}

struct Lab {
    mock: Mock,
    selection: Selection,
    file: Option<PathBuf>,
    /// Built once per scene, so switching away and back keeps what was typed.
    views: HashMap<Scene, AnyView>,
}

impl Lab {
    fn new(mock: Mock, selection: Selection, file: Option<PathBuf>) -> Self {
        phone::set_touch_sizes(selection.size == Size::Phone);
        Self {
            mock,
            selection,
            file,
            views: HashMap::new(),
        }
    }

    fn select(
        &mut self,
        change: impl FnOnce(&mut Selection),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.selection.clone();
        let mut next = before.clone();
        change(&mut next);
        self.selection = next.fit(&self.mock);
        if self.selection.theme != before.theme {
            set_theme(self.selection.theme(), cx);
        }
        if self.selection.size != before.size {
            phone::set_touch_sizes(self.selection.size == Size::Phone);
            window.resize(window_size(self.selection.size));
            cx.refresh_windows();
        }
        if let Some(file) = &self.file {
            selection::write(file, &self.selection);
        }
        cx.notify();
    }

    fn view(&mut self, option: &'static str, window: &mut Window, cx: &mut App) -> AnyView {
        let state = (self.mock.states.iter())
            .find(|s| s.0 == self.selection.state)
            .map_or("", |s| s.0);
        let scene = Scene { option, state };
        let build = self.mock.build;
        self.views
            .entry(scene)
            .or_insert_with_key(|scene| build(scene, window, cx))
            .clone()
    }

    fn select_box(
        &self,
        id: &'static str,
        label: &'static str,
        options: Vec<(SharedString, SharedString)>,
        selected: &str,
        change: fn(&mut Selection, &str),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lab = cx.entity();
        Select::new(id, label, options, SharedString::from(selected.to_string())).on_change(
            move |value, window, cx| {
                lab.update(cx, |lab, cx| {
                    lab.select(|selection| change(selection, value), window, cx)
                });
            },
        )
    }

    fn toolbar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = cx.theme().colors.clone();
        let on_phone = self.selection.size == Size::Phone;
        let lab = cx.entity();
        let pairs = |list: &[(&'static str, &'static str)]| -> Vec<(SharedString, SharedString)> {
            list.iter()
                .map(|(id, l)| ((*id).into(), (*l).into()))
                .collect()
        };
        let mut options = self.mock.options.clone();
        if options.len() > 1 && !on_phone {
            options.push((ALL, "Side by side"));
        }
        let option = SegmentedControl::new("lab-option", "Option")
            .options(options.iter().map(|(id, l)| SegmentOption::new(*id, *l)))
            .selected(Some(self.selection.option.clone()))
            .size(ControlSize::Small)
            .on_select(move |id, window, cx| {
                lab.update(cx, |lab, cx| {
                    lab.select(|s| s.option = id.to_string(), window, cx)
                });
            });
        let states = pairs(&self.mock.states);
        let state = (states.len() > 1).then(|| {
            self.select_box(
                "lab-state",
                "State",
                states,
                &self.selection.state,
                |s, v| s.state = v.into(),
                cx,
            )
        });
        let theme = self.select_box(
            "lab-theme",
            "Theme",
            ThemeId::ALL
                .map(|id| (id.key().into(), id.key().into()))
                .to_vec(),
            &self.selection.theme,
            |s, v| s.theme = v.into(),
            cx,
        );
        let sizes = self.select_box(
            "lab-size",
            "Size",
            Size::ALL
                .map(|s| (s.key().into(), s.label().into()))
                .to_vec(),
            self.selection.size.key(),
            |s, v| s.size = Size::from_key(v).unwrap_or(s.size),
            cx,
        );
        let can_frame = self.can_frame();
        let framed = self.selection.framed && can_frame;
        let frame = Button::new("lab-frame", "In app")
            .icon(IconName::PanelsTopLeft)
            .tooltip("Show the mock inside a stand-in for the app", None)
            .selected(framed)
            .disabled(!can_frame)
            .on_click(cx.listener(|lab, _, window, cx| {
                lab.select(|s| s.framed = !s.framed, window, cx);
            }));
        let reset = IconButton::new("lab-reset", IconName::RotateCcw, "Reset the mock")
            .tooltip(None)
            .on_click(cx.listener(|lab, _, _, cx| {
                lab.views.clear();
                cx.notify();
            }));
        // A desktop that draws no title bar leaves moving and closing to us.
        let bare = matches!(window.window_decorations(), Decorations::Client { .. });
        div()
            .id("lab-toolbar")
            .role(Role::Toolbar)
            .aria_label("Mock lab")
            .h_flex()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .px_2()
            .py_1p5()
            .bg(c.surface.chrome_track)
            .border_b_1()
            .border_color(c.border.default)
            .child(option)
            .children(state)
            .child(sizes)
            .child(theme)
            .child(frame)
            .child(reset)
            .when(bare, |el| {
                el.child(
                    div()
                        .id("lab-move")
                        .flex_1()
                        .h(ControlSize::Medium.height())
                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.start_window_move();
                        }),
                )
                .child(
                    IconButton::new("lab-close", IconName::X, "Close")
                        .on_click(|_, _, cx| cx.quit()),
                )
            })
    }

    /// The stand-in needs the width of a window and shows one option.
    fn can_frame(&self) -> bool {
        !self.selection.size.is_dock() && !self.selection.compares()
    }

    fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let slot = self.mock.slot;
        if self.selection.compares() {
            let options = self.mock.options.clone();
            let columns: Vec<_> = options
                .into_iter()
                .map(|(id, label)| {
                    let view = self.view(id, window, cx);
                    let title = Label::new(label).weight(FontWeight::MEDIUM);
                    div()
                        .v_flex()
                        .h_full()
                        .gap_2()
                        .map(|el| self.width(slot, el))
                        .child(title)
                        .child(self.sheet(slot, view, cx))
                })
                .collect();
            return div()
                .id("lab-columns")
                .flex()
                .size_full()
                .overflow_x_scroll()
                .gap_6()
                .p_4()
                .children(columns)
                .into_any_element();
        }
        let option = (self.mock.options.iter())
            .find(|o| o.0 == self.selection.option)
            .map_or("", |o| o.0);
        let view = self.view(option, window, cx);
        if self.selection.framed && self.can_frame() {
            return if self.selection.size == Size::Phone {
                frame::phone(self.mock.title, view, cx)
            } else {
                frame::desktop(self.mock.title, slot, view, cx)
            };
        }
        if self.selection.size == Size::Phone {
            return div().size_full().child(view).into_any_element();
        }
        div()
            .flex()
            .size_full()
            .justify_center()
            .p_4()
            .child(
                div()
                    .v_flex()
                    .h_full()
                    .map(|el| self.width(slot, el))
                    .child(self.sheet(slot, view, cx)),
            )
            .into_any_element()
    }

    /// Dock width for a dock panel, otherwise the space there is.
    fn width(&self, slot: Slot, el: gpui::Div) -> gpui::Div {
        match slot {
            _ if self.selection.size == Size::Narrow => el.flex_none().w(rems(narrow_width(slot))),
            _ if self.selection.size == Size::Panel => el.flex_none().w(rems(dock_width(slot))),
            Slot::Centre => el.flex_1().min_w_0(),
            dock => el.flex_none().w(rems(dock_width(dock))),
        }
    }

    /// The surface the mock has in the app, with an edge to set it off.
    fn sheet(&self, slot: Slot, view: AnyView, cx: &App) -> impl IntoElement + use<> {
        let c = &cx.theme().colors;
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.default)
            .bg(if slot == Slot::Centre {
                c.surface.editor
            } else {
                c.surface.chrome
            })
            .child(view)
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let toolbar = self.toolbar(window, cx);
        let stage = self.stage(window, cx);
        div()
            .key_context("Lab")
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .v_flex()
            .size_full()
            .font_family(FONT_SANS)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .bg(c.surface.editor)
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(stage))
            .children(ModalLayer::render(window, cx))
    }
}
