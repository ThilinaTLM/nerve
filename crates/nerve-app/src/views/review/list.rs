//! The review dialog's list: everything that waits, what was decided since the
//! dialog opened, and which items can do something broad.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, rems,
};
use nerve_client::contracts::ConfigurationReviewTargetScope as Scope;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::review::format::kind_line;
use crate::review::queue::{Entry, Queue};
use crate::review::target::icon;

/// `on_select` shows the item at an index.
pub fn item_list(
    queue: &Queue,
    scroll: &ScrollHandle,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let c = &cx.theme().colors;
    let on_select = Rc::new(on_select);
    let rows = queue.entries.iter().enumerate().map(|(ix, entry)| {
        let on_select = on_select.clone();
        row(ix, entry, ix == queue.index, cx)
            .on_click(move |_, window, cx| on_select(ix, window, cx))
    });
    v_flex()
        .flex_none()
        .w(rems(15.))
        .bg(c.surface.chrome)
        .border_r_1()
        .border_color(c.border.variant)
        .child(
            h_flex().flex_none().h(rems(2.25)).px_3().child(
                Label::new(format!("{} to review", queue.undecided())).color(TextColor::Muted),
            ),
        )
        .child(
            v_flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    v_flex()
                        .id("review-queue")
                        .role(Role::List)
                        .aria_label("Items to review")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .px_1()
                        .pb_1()
                        .gap_0p5()
                        .children(rows),
                )
                .child(Scrollbar::new("review-queue-scrollbar", scroll.clone())),
        )
        .into_any_element()
}

fn row(ix: usize, entry: &Entry, selected: bool, cx: &App) -> gpui::Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    let (hover, focus) = (c.ghost.hover, c.border.focused);
    let review = entry.review.as_ref();
    let name = review.map_or_else(|| entry.target.id.clone(), |r| r.name.clone());
    let kind = review.map_or_else(
        || match entry.target.scope {
            Scope::User => "User".to_string(),
            Scope::Project => "Project".to_string(),
        },
        kind_line,
    );
    let broad = review.is_some_and(|r| r.items.iter().any(|i| i.broad));
    let mark = match entry.trusted {
        Some(true) => Some((IconName::Check, TextColor::from(Tone::Success), "Trusted")),
        Some(false) => Some((IconName::CircleSlash, TextColor::Muted, "Declined")),
        None if broad => Some((
            IconName::TriangleAlert,
            TextColor::from(Tone::Warning),
            "Broad access",
        )),
        None => None,
    };
    let mut label = format!("{name}, {kind}");
    if let Some((_, _, state)) = mark {
        label = format!("{label}, {state}");
    }
    h_flex()
        .id(("review-queue-item", ix))
        .role(Role::ListItem)
        .aria_label(SharedString::from(label))
        .aria_selected(selected)
        .tab_index(0)
        .flex_none()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(radius::MD)
        .border_1()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .focus_visible(move |s| s.border_color(focus))
        .map(|el| {
            if selected {
                el.bg(c.element.active)
            } else {
                el.hover(move |s| s.bg(hover))
            }
        })
        .when(entry.trusted.is_some() && !selected, |el| el.opacity(0.6))
        .child(
            Icon::new(icon(entry.target.kind))
                .size(IconSize::Small)
                .color(TextColor::Muted),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(Label::new(name).truncate())
                .child(
                    Label::new(kind)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted)
                        .truncate(),
                ),
        )
        .children(mark.map(|(icon, color, _)| Icon::new(icon).size(IconSize::Small).color(color)))
}
