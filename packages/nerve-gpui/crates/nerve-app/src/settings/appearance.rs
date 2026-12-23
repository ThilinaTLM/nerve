//! Appearance in the native client: the theme and the UI size, both kept on
//! this computer in local storage. The web's desktop options (header style,
//! close to tray) are not offered: the native shell has neither.

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{FieldRow, RowText, SettingsSection};
use nerve_ui::prelude::*;
use nerve_ui::style::{DEFAULT_REM_SIZE, MAX_REM_SIZE, MIN_REM_SIZE};
use nerve_ui::{Theme, ThemeId, set_theme};

use super::view::{SettingsView, SettingsViewEvent};
use crate::local_storage::LocalStorage;

/// Family order (Nerve, Melange, Graphite, Indigo), as the web lists them.
pub(crate) fn theme_card_text(theme: ThemeId) -> (&'static str, &'static str, IconName) {
    match theme {
        ThemeId::NerveLight => (
            "Nerve Light",
            "Warm paper with an ember accent",
            IconName::Flame,
        ),
        ThemeId::NerveDark => (
            "Nerve Dark",
            "Warm umber with an ember accent",
            IconName::Flame,
        ),
        ThemeId::MelangeLight => (
            "Melange Light",
            "Warm paper with soft orange and pastels",
            IconName::Coffee,
        ),
        ThemeId::MelangeDark => (
            "Melange Dark",
            "Warm cocoa with soft orange and pastels",
            IconName::Coffee,
        ),
        ThemeId::Graphite => (
            "Graphite",
            "Neutral near-black with an ember accent",
            IconName::Layers,
        ),
        ThemeId::Indigo => (
            "Indigo",
            "Deep indigo with a golden accent",
            IconName::Sparkles,
        ),
    }
}

fn percent(size: f32) -> String {
    format!("{}%", (size / DEFAULT_REM_SIZE * 100.).round())
}

/// A miniature of the theme's surfaces and accent.
fn swatch(theme: ThemeId) -> impl IntoElement {
    let colors = Theme::new(theme).colors;
    let line = colors.text.default;
    let bar = move |width: f32, alpha: f32| {
        div()
            .h(rems(0.25))
            .w(gpui::relative(width))
            .rounded_full()
            .bg(line.opacity(alpha))
    };
    h_flex()
        .w_full()
        .h(rems(3.5))
        .items_stretch()
        .gap_1()
        .p_1()
        .rounded(nerve_ui::style::radius::MD)
        .border_1()
        .border_color(colors.border.default)
        .bg(colors.surface.editor)
        .child(
            div()
                .w(rems(0.375))
                .flex_none()
                .rounded(nerve_ui::style::radius::SM)
                .bg(colors.surface.chrome),
        )
        .child(
            v_flex()
                .flex_1()
                .gap_1()
                .child(
                    v_flex()
                        .gap_1()
                        .p_1()
                        .rounded(nerve_ui::style::radius::LG)
                        .bg(colors.surface.card)
                        .child(bar(1., 0.3))
                        .child(bar(0.66, 0.2)),
                )
                .child(
                    div()
                        .h(rems(0.5))
                        .w(gpui::relative(0.66))
                        .rounded(nerve_ui::style::radius::MD)
                        .bg(colors.solid.accent),
                ),
        )
}

impl SettingsView {
    fn theme_card(&self, theme: ThemeId, cx: &mut Context<Self>) -> AnyElement {
        let (label, description, icon) = theme_card_text(theme);
        let selected = cx.theme().id == theme;
        let c = cx.theme().colors.clone();
        div()
            .id(SharedString::from(format!("theme-{}", theme.key())))
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_toggled(if selected {
                gpui::accesskit::Toggled::True
            } else {
                gpui::accesskit::Toggled::False
            })
            .tab_index(0)
            .cursor_pointer()
            .w(rems(13.))
            .flex_grow(1.)
            .v_flex()
            .gap_1p5()
            .p_2()
            .rounded(nerve_ui::style::radius::LG)
            .border_1()
            .border_color(if selected {
                c.border.focused
            } else {
                c.border.default
            })
            .when(selected, |el| el.bg(c.ghost.selected))
            .hover(|el| el.bg(c.ghost.hover))
            .focus_visible(|el| el.border_color(c.border.focused))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                LocalStorage::set(cx, crate::start::THEME_KEY, theme.key());
                set_theme(theme, cx);
            }))
            .child(swatch(theme))
            .child(
                h_flex()
                    .gap_1p5()
                    .child(Icon::new(icon).size(IconSize::Small))
                    .child(div().flex_1().child(label))
                    .when(selected, |el| {
                        el.child(
                            Icon::new(IconName::Check)
                                .size(IconSize::Small)
                                .color(TextColor::Accent),
                        )
                    }),
            )
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(description),
            )
            .into_any_element()
    }

    pub(super) fn appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let themes: Vec<_> = ThemeId::ALL
            .iter()
            .map(|theme| self.theme_card(*theme, cx))
            .collect();
        let rem = f32::from(window.rem_size());
        let mut sizes: Vec<f32> = (MIN_REM_SIZE as u32..=MAX_REM_SIZE as u32)
            .map(|s| s as f32)
            .collect();
        if !sizes.contains(&rem) {
            sizes.push(rem);
            sizes.sort_by(f32::total_cmp);
        }
        let options = sizes
            .iter()
            .map(|size| {
                let label = if *size == DEFAULT_REM_SIZE {
                    format!("{} (default)", percent(*size))
                } else {
                    percent(*size)
                };
                (SharedString::from(size.to_string()), label.into())
            })
            .collect();
        let weak = cx.weak_entity();
        let size = Select::new(
            SharedString::from(format!("{}-ui-size", self.tab_id)),
            "UI size",
            options,
            rem.to_string(),
        )
        .full_width()
        .on_change(move |value, _, cx| {
            let Ok(size) = value.parse::<f32>() else {
                return;
            };
            let _ = weak.update(cx, |_, cx| cx.emit(SettingsViewEvent::SetRemSize(size)));
        });
        SettingsSection::new("appearance", "Appearance")
            .divided()
            .row(
                v_flex()
                    .w_full()
                    .gap_2()
                    .px_3()
                    .py_2p5()
                    .child("Theme")
                    .child(
                        h_flex()
                            .id("themes")
                            .role(Role::RadioGroup)
                            .aria_label("Theme")
                            .w_full()
                            .flex_wrap()
                            .items_stretch()
                            .gap_2()
                            .children(themes),
                    ),
            )
            .row(
                FieldRow::new(RowText::new("UI size").description("Scales the whole interface."))
                    .control(div().w_full().child(size))
                    .stacked(self.stack_rows(window)),
            )
            .into_any_element()
    }
}
