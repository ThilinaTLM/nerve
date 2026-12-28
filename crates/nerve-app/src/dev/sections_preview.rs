//! `PanelSections` over three sections, one with a long tree
//! (`NERVE_GPUI_SECTIONS_PREVIEW=1`), run without a daemon. The layout is
//! stored like a panel's, per project.

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, Render, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, px, rems, size,
};
use gpui_platform::application;
use nerve_ui::components::tree::{NodeSpec, TreeView};
use nerve_ui::components::{PanelSections, Section, SectionsLayout, panel_scroll_body};
use nerve_ui::prelude::*;
use nerve_ui::{Assets, Theme, ThemeId};

use crate::local_storage::LocalStorage;
use crate::sections_storage;

const PANEL: &str = "sections-preview";
const PROJECT: &str = "preview";
const ROWS: u32 = 10_000;

pub fn run(theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::components::tree::bind_keys(cx);
        crate::actions::bind_keys(cx);
        LocalStorage::init(
            &std::env::temp_dir().join("nerve-gpui-sections-preview"),
            cx,
        );
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(
            None,
            size(px(window_size.0.min(420.)), px(window_size.1)),
            cx,
        );
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(Preview::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct Preview {
    layout: SectionsLayout,
    tree: Entity<TreeView<u32>>,
}

impl Preview {
    fn new(cx: &mut Context<Self>) -> Self {
        let tree = cx.new(|cx| {
            TreeView::new(
                "sections-preview-tree",
                |row, _state, _window, _cx| {
                    div()
                        .w_full()
                        .truncate()
                        .child(row.label.to_string())
                        .into_any_element()
                },
                cx,
            )
        });
        tree.update(cx, |t, cx| {
            t.update_model(cx, |m| {
                m.set_children(
                    None,
                    (0..ROWS)
                        .map(|i| NodeSpec::leaf(i, format!("file-{i:05}.rs")))
                        .collect(),
                )
            })
        });
        Self {
            layout: sections_storage::load(cx, PANEL, PROJECT),
            tree,
        }
    }
}

fn text_body(text: &'static str) -> impl IntoElement {
    div().size_full().px_2().text_role(TextRole::Ui).child(text)
}

impl Render for Preview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let this = cx.entity().downgrade();
        let tree_body = panel_scroll_body(
            "sections-preview-scroll",
            self.tree.read(cx).scroll_handle(),
            self.tree.clone(),
        );
        v_flex()
            .size_full()
            .font_family(nerve_ui::style::FONT_SANS)
            .bg(c.surface.chrome)
            .text_color(c.text.default)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .m_2()
                    .border_1()
                    .border_color(c.border.default)
                    .rounded_md()
                    .w(rems(24.))
                    .child(
                        PanelSections::new("sections-preview-stack", self.layout.clone())
                            .section(
                                Section::new("list", "Repositories")
                                    .count("2")
                                    .headerless()
                                    .fit_content()
                                    .min_height(2.)
                                    .auto_max_share(0.5)
                                    .content_height(60.)
                                    .body(text_body("two repositories")),
                            )
                            .section(
                                Section::new("branch", "Branch")
                                    .header_extra(Label::new("main").color(TextColor::Muted))
                                    .auto_max_share(0.45)
                                    .content_height(90.)
                                    .body(text_body("selected branch")),
                            )
                            .section(
                                Section::new("changes", "Changes")
                                    .count(ROWS.to_string())
                                    .min_height(6.)
                                    .body(tree_body),
                            )
                            .on_change(move |layout, _, cx| {
                                sections_storage::save(cx, PANEL, PROJECT, &layout);
                                this.update(cx, |this, cx| {
                                    this.layout = layout;
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
            )
    }
}
