//! `PanelSections`: VS Code-style sections stacked in a panel, each with a
//! header that collapses it and a body that gets the remaining height; a
//! port of the web's `PanelSplit` (`panel-split.svelte`).
//!
//! Heights come from [`section_heights`](super::panel_sections_sizing): a
//! collapsed section is its header, one open section (the lowest by default)
//! fills what is left, the others fit their content up to `auto_max_share`
//! of the height or have the size the user dragged. 1px dividers between
//! sections resize the one above (drag; with the divider focused: arrows
//! move by 16px, Enter returns to automatic; double-click also resets).
//! Height changes ease over 200ms, except while dragging, on a panel resize
//! and with reduced motion.
//!
//! State lives with the consumer: a serializable [`SectionsLayout`] passed
//! in every render and a change handler that stores the new one (and
//! notifies its view). Only transient state (measured height, animation,
//! focus) is kept here. Natural content heights cannot be measured for
//! virtualised bodies, so a section reports its own via
//! [`Section::content_height`]; without it automatic sizing uses the
//! minimum. A body should fill its slot (`size_full()`/`flex_1()`,
//! `min_h_0()`) and scroll itself.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, DragMoveEvent, ElementId, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder,
    px,
};

use super::button::Disclosure;
use super::panel_sections_sizing::{
    SectionSizing, SectionsLayout, is_divider_draggable, is_open, section_heights, size_for,
};
use crate::label::{Label, TextColor};
use crate::motion::{EASE_OUT, Tween};
use crate::style::{h_flex, v_flex};
use crate::theme::ActiveTheme;

/// Header height of a section, in rems (the web's `h-8`).
pub const SECTION_HEADER_REMS: f32 = 2.;
/// Pixels a focused divider moves per arrow key.
pub const KEY_STEP_PX: f32 = 16.;
/// Duration of height changes.
pub const TRANSITION: Duration = Duration::from_millis(200);
const DIVIDER_PX: f32 = 1.;
/// Grab area of a divider, centred on its line.
const DIVIDER_GRAB_PX: f32 = 8.;

type ChangeHandler = Rc<dyn Fn(SectionsLayout, &mut Window, &mut App)>;

/// One section: its header parts, sizing rules and body.
pub struct Section {
    id: SharedString,
    title: SharedString,
    count: Option<SharedString>,
    header_extra: Option<AnyElement>,
    actions: Option<AnyElement>,
    body: Option<AnyElement>,
    headerless: bool,
    collapsible: bool,
    default_collapsed: bool,
    min_rems: f32,
    auto_max_share: f32,
    fill: Option<i32>,
    fit_content: bool,
    content_px: f32,
}

impl Section {
    /// `id` is stable and keys the section in the [`SectionsLayout`].
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            count: None,
            header_extra: None,
            actions: None,
            body: None,
            headerless: false,
            collapsible: true,
            default_collapsed: false,
            min_rems: SECTION_HEADER_REMS + 2.,
            auto_max_share: 1.,
            fill: None,
            fit_content: false,
            content_px: 0.,
        }
    }

    /// Muted count (or meta text) after the title.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// Extra content in the header between the title and the actions (the
    /// web's branch row); it takes the free width.
    pub fn header_extra(mut self, el: impl IntoElement) -> Self {
        self.header_extra = Some(el.into_any_element());
        self
    }

    /// Trailing actions; clicking them does not toggle the section.
    pub fn actions(mut self, el: impl IntoElement) -> Self {
        self.actions = Some(el.into_any_element());
        self
    }

    pub fn body(mut self, el: impl IntoElement) -> Self {
        self.body = Some(el.into_any_element());
        self
    }

    /// No header and never collapsed: the body alone (the repository list).
    pub fn headerless(mut self) -> Self {
        self.headerless = true;
        self.collapsible = false;
        self
    }

    /// False keeps the section open (the header, if any, has no chevron).
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// Starts collapsed until the layout says otherwise.
    pub fn default_collapsed(mut self) -> Self {
        self.default_collapsed = true;
        self
    }

    /// Smallest height while open, header included, in rems. Default 4.
    pub fn min_height(mut self, rems: f32) -> Self {
        self.min_rems = rems;
        self
    }

    /// Cap of the automatic height as a share (0..1) of the panel height.
    pub fn auto_max_share(mut self, share: f32) -> Self {
        self.auto_max_share = share;
        self
    }

    /// The open section with the highest priority fills the rest. Default:
    /// its position, so the lowest open section fills.
    pub fn fill(mut self, priority: i32) -> Self {
        self.fill = Some(priority);
        self
    }

    /// Lets the automatic height go below the minimum for short content.
    pub fn fit_content(mut self) -> Self {
        self.fit_content = true;
        self
    }

    /// Natural height of the body in pixels (rows × row height); the header
    /// is added. Drives the automatic height.
    pub fn content_height(mut self, px: f32) -> Self {
        self.content_px = px;
        self
    }
}

/// The stack. Give it an `id` unique within the window.
#[derive(IntoElement)]
pub struct PanelSections {
    id: SharedString,
    layout: SectionsLayout,
    sections: Vec<Section>,
    on_change: Option<ChangeHandler>,
}

impl PanelSections {
    pub fn new(id: impl Into<SharedString>, layout: SectionsLayout) -> Self {
        Self {
            id: id.into(),
            layout,
            sections: Vec::new(),
            on_change: None,
        }
    }

    pub fn section(mut self, section: Section) -> Self {
        self.sections.push(section);
        self
    }

    pub fn sections(mut self, sections: impl IntoIterator<Item = Section>) -> Self {
        self.sections.extend(sections);
        self
    }

    /// Called with the new layout after every user change (toggle, drag,
    /// key). The owner stores it, re-renders and persists it.
    pub fn on_change(
        mut self,
        handler: impl Fn(SectionsLayout, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// Transient state: measured height, animation and divider focus.
#[derive(Default)]
struct State {
    total: f32,
    last_total: f32,
    ids: Vec<SharedString>,
    tweens: Vec<Tween>,
    /// The heights the tweens move to, and which sections were open then.
    targets: Vec<f32>,
    open: Vec<bool>,
    dividers: Vec<FocusHandle>,
    dragging: Option<usize>,
}

#[derive(Clone)]
struct DraggedDivider {
    scope: SharedString,
    index: usize,
}

struct DragGhost;

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        div()
    }
}

impl RenderOnce for PanelSections {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| State::default());
        let rem = f32::from(window.rem_size());
        let scope = self.id.clone();
        let n = self.sections.len();

        let sizing: Vec<SectionSizing> = self
            .sections
            .iter()
            .map(|s| {
                let header_px = if s.headerless {
                    0.
                } else {
                    SECTION_HEADER_REMS * rem
                };
                SectionSizing {
                    collapsible: s.collapsible,
                    default_collapsed: s.default_collapsed,
                    auto_max_share: s.auto_max_share,
                    fill: s.fill,
                    header_px,
                    fit_content: s.fit_content,
                    ..SectionSizing::new(s.id.to_string(), s.min_rems * rem)
                }
            })
            .collect();
        let content: Vec<f32> = self
            .sections
            .iter()
            .zip(&sizing)
            .map(|(s, z)| {
                if s.content_px > 0. {
                    z.header_px + s.content_px
                } else {
                    0.
                }
            })
            .collect();

        // Focus handles for the dividers, and a fresh animation when the
        // set of sections changes.
        let ids: Vec<SharedString> = self.sections.iter().map(|s| s.id.clone()).collect();
        let dragging_now = cx.has_active_drag();
        let (total, last_total) = state.update(cx, |st, cx| {
            while st.dividers.len() + 1 < n {
                st.dividers.push(cx.focus_handle().tab_stop(true));
            }
            if !dragging_now {
                st.dragging = None;
            }
            (st.total, st.last_total)
        });
        let heights = section_heights(&sizing, &self.layout, total, &content);

        let now = cx.background_executor().now();
        let snap = dragging_now
            || cx.reduce_motion()
            || (total - last_total).abs() > 0.5
            || state.read(cx).ids != ids;
        let open: Vec<bool> = sizing.iter().map(|s| is_open(s, &self.layout)).collect();
        let (shown, animating) = state.update(cx, |st, _| {
            // Opening and closing a section moves; new content takes its
            // height at once, or it would cover what is beside it meanwhile.
            let snap = snap || (st.targets != heights && st.open == open);
            st.targets.clone_from(&heights);
            st.open.clone_from(&open);
            if st.ids != ids {
                st.tweens = heights.iter().map(|h| Tween::at(*h)).collect();
                st.ids = ids.clone();
            }
            st.last_total = total;
            let mut animating = false;
            let shown: Vec<f32> = st
                .tweens
                .iter_mut()
                .zip(&heights)
                .map(|(tween, target)| {
                    let frame = tween.frame(now, *target, TRANSITION, EASE_OUT, snap);
                    animating |= frame.animating;
                    frame.value
                })
                .collect();
            (shown, animating)
        });
        if animating {
            window.request_animation_frame();
        }

        let colors = cx.theme().colors.clone();
        let on_change = self.on_change.clone();
        let layout = self.layout.clone();
        let mut root = v_flex()
            .id(ElementId::from(scope.clone()))
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(
                canvas(
                    {
                        let state = state.clone();
                        move |bounds, window, cx| {
                            let height = f32::from(bounds.size.height) - dividers_px(n);
                            if (state.read(cx).total - height).abs() > 0.5 {
                                // gpui draws no frame for a notification sent
                                // while it draws.
                                window.defer(cx, move |_, cx| {
                                    state.update(cx, |st, cx| {
                                        st.total = height;
                                        cx.notify();
                                    });
                                });
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );

        // A drag sets the height of the section above the divider from the
        // pointer's position, so it needs no start state.
        root = root.on_drag_move({
            let scope = scope.clone();
            let sizing = sizing.clone();
            let layout = layout.clone();
            let on_change = on_change.clone();
            let shown = shown.clone();
            let state = state.clone();
            move |e: &DragMoveEvent<DraggedDivider>, window, cx| {
                let drag = e.drag(cx).clone();
                if drag.scope != scope || !is_divider_draggable(&sizing, &layout, drag.index) {
                    return;
                }
                let above: f32 =
                    shown[..drag.index].iter().sum::<f32>() + drag.index as f32 * DIVIDER_PX;
                let height = f32::from(e.event.position.y - e.bounds.top()) - above;
                let total = state.read(cx).total;
                state.update(cx, |st, cx| {
                    if st.dragging != Some(drag.index) {
                        st.dragging = Some(drag.index);
                        cx.notify();
                    }
                });
                if let (Some(on_change), Some(size)) = (&on_change, size_for(height, total)) {
                    on_change(
                        layout.with_size(&sizing[drag.index].id, Some(size)),
                        window,
                        cx,
                    );
                }
            }
        });

        let mut dividers = Vec::new();
        for (index, section) in self.sections.into_iter().enumerate() {
            let spec = &sizing[index];
            let open = is_open(spec, &layout);
            let height = shown[index];
            let show_body = open || height > spec.header_px + 0.5;

            let header = (!section.headerless).then(|| {
                let toggle = {
                    let (layout, id, on_change) =
                        (layout.clone(), spec.id.clone(), on_change.clone());
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        if let Some(on_change) = &on_change {
                            on_change(layout.with_collapsed(&id, open), window, cx);
                        }
                    })
                };
                let key = |suffix: &str| {
                    ElementId::from(SharedString::from(format!(
                        "{scope}-{}-{suffix}",
                        section.id
                    )))
                };
                let group = SharedString::from(format!("{scope}-{}-header", section.id));
                let name = if section.title.is_empty() {
                    section.id.clone()
                } else {
                    section.title.clone()
                };
                let focus = colors.border.focused;
                // The header is the control, as the web's section button:
                // the chevron is a bare icon that brightens on hover.
                h_flex()
                    .id(key("header"))
                    .flex_none()
                    .h(px(spec.header_px))
                    .px_2()
                    .gap_1p5()
                    .when(section.collapsible, |el| {
                        el.group(group.clone())
                            .role(Role::Button)
                            .aria_label(name)
                            .aria_expanded(open)
                            .tab_index(0)
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(move |st| st.border_color(focus))
                            .cursor_pointer()
                            .on_click(move |_, window, cx| toggle(window, cx))
                            .child(Disclosure::new(open).group(group))
                    })
                    .child(Label::new(section.title.clone()).weight(gpui::FontWeight::MEDIUM))
                    .children(
                        section
                            .count
                            .clone()
                            .map(|c| Label::new(c).color(TextColor::Muted)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .children(section.header_extra),
                    )
                    .children(section.actions.map(|actions| {
                        h_flex()
                            .id(key("actions"))
                            .flex_none()
                            .gap_0p5()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(actions)
                    }))
            });

            root = root.child(
                v_flex()
                    .flex_none()
                    .w_full()
                    .h(px(height))
                    .overflow_hidden()
                    .children(header)
                    .when(show_body, |el| {
                        // A flex column, so a `flex_1()` body fills it.
                        el.child(
                            v_flex()
                                .flex_1()
                                .min_h_0()
                                .overflow_hidden()
                                .children(section.body),
                        )
                    }),
            );

            if index + 1 < n {
                // The line's slot in the flow; the line and its grab area
                // are drawn over the sections after the loop.
                root = root.child(div().flex_none().w_full().h(px(DIVIDER_PX)));
                let top = shown[..=index].iter().sum::<f32>() + index as f32 * DIVIDER_PX;
                dividers.push(divider(
                    &scope,
                    index,
                    top,
                    &sizing,
                    &layout,
                    &state,
                    shown[index],
                    total,
                    on_change.clone(),
                    window,
                    cx,
                    &colors,
                ));
            }
        }
        // Painted after every section so a grab area overlaps the sections
        // on both sides, yet in the normal paint order, so popovers (which
        // are deferred) stay above the lines.
        root.children(dividers)
    }
}

fn dividers_px(n: usize) -> f32 {
    n.saturating_sub(1) as f32 * DIVIDER_PX
}

#[allow(clippy::too_many_arguments)]
fn divider(
    scope: &SharedString,
    index: usize,
    top: f32,
    sizing: &[SectionSizing],
    layout: &SectionsLayout,
    state: &gpui::Entity<State>,
    height: f32,
    total: f32,
    on_change: Option<ChangeHandler>,
    window: &mut Window,
    cx: &mut App,
    colors: &crate::theme::Colors,
) -> AnyElement {
    let active = is_divider_draggable(sizing, layout, index);
    let handle = state.read(cx).dividers.get(index).cloned();
    let dragged = state.read(cx).dragging == Some(index);
    let focused = active && handle.as_ref().is_some_and(|h| h.is_focused(window));
    let line = if dragged || focused {
        colors.border.focused
    } else {
        colors.border.default
    };
    let hover = colors.border.focused;
    let id = sizing[index].id.clone();
    let group = SharedString::from(format!("{scope}-divider-{index}"));
    let reset = {
        let (layout, id, on_change) = (layout.clone(), id.clone(), on_change.clone());
        move |window: &mut Window, cx: &mut App| {
            if let Some(on_change) = &on_change {
                on_change(layout.with_size(&id, None), window, cx);
            }
        }
    };

    div()
        .id(ElementId::from(group.clone()))
        .group(group.clone())
        .absolute()
        .top(px(top - (DIVIDER_GRAB_PX - DIVIDER_PX) / 2.))
        .left_0()
        .w_full()
        .h(px(DIVIDER_GRAB_PX))
        .flex()
        .items_center()
        .when(active, |el| {
            let payload = DraggedDivider {
                scope: scope.clone(),
                index,
            };
            let reset_click = reset.clone();
            let layout = layout.clone();
            el.cursor_row_resize()
                .when_some(handle, |el, handle| el.track_focus(&handle))
                .on_drag(payload, |_, _, _, cx| cx.new(|_| DragGhost))
                .on_click(move |e, window, cx| {
                    if e.click_count() >= 2 {
                        reset_click(window, cx);
                    }
                })
                .on_key_down(move |e: &KeyDownEvent, window, cx| {
                    let step = match e.keystroke.key.as_str() {
                        "up" => -KEY_STEP_PX,
                        "down" => KEY_STEP_PX,
                        "enter" => {
                            reset(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    if let (Some(on_change), Some(size)) =
                        (&on_change, size_for(height + step, total))
                    {
                        on_change(layout.with_size(&id, Some(size)), window, cx);
                    }
                    cx.stop_propagation();
                })
        })
        .child(
            div()
                .w_full()
                .h(px(DIVIDER_PX))
                .bg(line)
                .when(active, |el| el.group_hover(group, move |s| s.bg(hover))),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/panel_sections.rs"]
mod tests;
