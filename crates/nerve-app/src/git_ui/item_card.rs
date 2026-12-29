//! `ItemCard`: a pull request or an issue as a card. State icon, number,
//! author and age, copy-link and open-on-GitHub buttons, the title, and a
//! footer that differs by kind ([`PrCard`](super::pr_card::PrCard),
//! [`IssueCard`](super::issue_card::IssueCard)). A click opens it, a right
//! click asks for its menu, and dragging it onto the composer mentions it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Div, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use nerve_ui::IconSize;
use nerve_ui::components::{IconButton, panel_card};
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_SANS;

type Handler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
type MenuHandler = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App) + 'static>;

/// A pull request or issue being dragged: the composer mentions its URL.
#[derive(Clone)]
pub struct DraggedItem {
    pub url: String,
}

struct DragPreview {
    icon: IconName,
    label: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        h_flex()
            .gap_1p5()
            .px_2()
            .h(ControlSize::Medium.height())
            .max_w(rems(20.))
            .elevation(Elevation::Elevated, cx)
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .font_family(FONT_SANS)
            .child(
                Icon::new(self.icon)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            )
            .child(div().min_w_0().truncate().child(self.label.clone()))
    }
}

/// What a click and a right click do.
#[derive(Default)]
pub struct ItemActions {
    open: Option<Handler>,
    menu: Option<MenuHandler>,
}

impl ItemActions {
    pub fn on_open(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(handler));
        self
    }

    /// A right click, with the pointer position.
    pub fn on_menu(
        mut self,
        handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(handler));
        self
    }
}

/// The comment count of a footer; nothing without comments.
pub(super) fn comment_count(count: u64) -> Option<Div> {
    (count > 0).then(|| footer_mark(IconName::MessageSquare, TextColor::Muted, count.to_string()))
}

/// A small icon with its text in a footer.
pub(super) fn footer_mark(icon: IconName, color: TextColor, text: String) -> Div {
    h_flex()
        .flex_none()
        .gap_1()
        .child(Icon::new(icon).size(IconSize::XSmall).color(color))
        .child(Label::new(text).color(TextColor::Muted))
}

#[derive(IntoElement)]
pub(super) struct ItemCard {
    /// Unique among the cards shown.
    pub id: SharedString,
    /// "PR" or "issue", in the names of the buttons.
    pub noun: &'static str,
    pub icon: IconName,
    pub tone: Tone,
    /// "Open pull request", for screen readers.
    pub state: SharedString,
    pub number: u64,
    pub author: Option<String>,
    pub age: String,
    pub title: SharedString,
    pub url: String,
    /// After the author and age.
    pub mark: Option<AnyElement>,
    pub footer: Option<AnyElement>,
    /// What an expanded card lists.
    pub below: Option<AnyElement>,
    pub actions: ItemActions,
}

impl RenderOnce for ItemCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let (id, number, noun, icon) = (self.id, self.number, self.noun, self.icon);
        let author = self.author.unwrap_or_else(|| "unknown".into());
        let meta = if self.age.is_empty() {
            author
        } else {
            format!("{author} \u{b7} {}", self.age)
        };
        let (copy_url, open_url) = (self.url.clone(), self.url.clone());
        let drag = DraggedItem { url: self.url };
        let drag_label = SharedString::from(format!("#{number} {}", self.title));
        // The card is a raised surface; hover steps over it.
        let hover = c.surface.card.blend(c.ghost.hover);
        let focus = c.border.focused;
        let header = h_flex()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-state")))
                    .flex_none()
                    .role(Role::Image)
                    .aria_label(self.state)
                    .child(Icon::new(icon).size(IconSize::Medium).color(self.tone)),
            )
            .child(div().flex_none().font_mono().child(format!("#{number}")))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(c.text.muted)
                    .child(meta),
            )
            .children(self.mark)
            .child(div().flex_1())
            .child(
                h_flex()
                    .flex_none()
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{id}-copy")),
                            IconName::Link,
                            format!("Copy link to {noun} #{number}"),
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_url.clone()));
                        }),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{id}-github")),
                            IconName::ExternalLink,
                            format!("Open {noun} #{number} on GitHub"),
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            crate::markdown::links::open_web(&open_url, cx);
                        }),
                    ),
            );
        let title = div()
            .text_color(c.text.default)
            .line_clamp(2)
            .text_ellipsis()
            .child(self.title.clone());
        let on_open = self.actions.open;
        let on_menu = self.actions.menu;
        let key_open = on_open.clone();
        panel_card(cx)
            .id(SharedString::from(format!("{id}-card")))
            .role(Role::ListItem)
            .aria_label(format!("#{number} {}", self.title))
            .tab_index(0)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_1().border_color(focus))
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space")
                    && let Some(open) = &key_open
                {
                    cx.stop_propagation();
                    open(window, cx);
                }
            })
            .on_click(move |event, window, cx| {
                // The second click of a double-click may have been meant for
                // a row that the card just took the place of.
                if event.click_count() > 1 {
                    return;
                }
                if let Some(open) = &on_open {
                    open(window, cx);
                }
            })
            .on_menu_gesture(move |at: &Point<Pixels>, window, cx| {
                if let Some(menu) = &on_menu {
                    cx.stop_propagation();
                    menu(*at, window, cx);
                }
            })
            .on_drag(drag, move |_, _, _, cx| {
                cx.new(|_| DragPreview {
                    icon,
                    label: drag_label.clone(),
                })
            })
            .child(header)
            .child(title)
            .children(self.footer)
            .children(self.below)
    }
}
