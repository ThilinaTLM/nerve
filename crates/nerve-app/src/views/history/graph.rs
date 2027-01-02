//! Drawing the graph: cards, the lines between them, their menu and the
//! floating bars.

use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, CursorStyle, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement,
    PathBuilder, Pixels, Point, Role, ScrollEvent, SharedString, StatefulInteractiveElement,
    Styled, Window, anchored, canvas, deferred, div, point, px,
};
use nerve_ui::components::{ContextMenu, MenuEntry};
use nerve_ui::phone::menu_margin;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::HistoryPane;
use super::camera::{LEVEL, MAX_ZOOM, MIN_ZOOM, Placed};
use super::layout::WIDTH;
use crate::actions::Dismiss;
use crate::branches::{Card, CardKind};
use crate::relative_time::{RelativeStyle, now_ms, relative_time_label};

const LOCKED: &str = "You can switch or fork when Nerve has finished.";
/// A press that moves further than this is a drag, not a click.
const CLICK_SLOP: f32 = 4.;
/// Lines of the text in an open card.
const OPEN_LINES: usize = 14;

/// What every card of a frame needs to know.
struct Frame {
    path: HashSet<usize>,
    locked: bool,
}

type Run = fn(&mut HistoryPane, usize, &mut Window, &mut Context<HistoryPane>);

impl HistoryPane {
    pub(super) fn graph(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let frame = Frame {
            path: self.on_path(),
            locked: self.locked(cx),
        };
        let placed = self.placed();
        let edges = self.edges(&placed, &frame, cx);
        // Zoomed out, an open card is wider than its column: drawn last.
        let (top, rest): (Vec<_>, Vec<_>) = (placed.iter())
            .filter(|p| self.in_view(p))
            .partition(|p| self.tweens.contains_key(&p.item.card));
        let boxes: Vec<AnyElement> = (rest.into_iter().chain(top))
            .map(|p| match p.item.folded {
                0 => self.card(p, &frame, cx),
                _ => self.folded_run(p, cx),
            })
            .collect();
        let this = cx.weak_entity();
        let probe = canvas(
            move |bounds, window, cx| {
                window.defer(cx, move |_, cx| {
                    this.update(cx, |this, cx| {
                        let resized = this.view.size != bounds.size;
                        this.view = bounds;
                        if !this.placed || resized {
                            this.first_view(cx);
                        }
                    })
                    .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let layer = self.bars(&frame, cx);
        let menu = self.menu_overlay(&frame, window, cx);
        let colors = cx.theme().colors.clone();
        // With a card selected, its edge shows where the keyboard is.
        let ring = self.picked.is_none()
            && self.focus.is_focused(window)
            && window.last_input_was_keyboard();
        div()
            .id("history-graph")
            .role(Role::Group)
            .aria_label("Conversation graph")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(colors.surface.editor)
            .when(self.drag.is_some(), |el| el.cursor(CursorStyle::ClosedHand))
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(40.));
                let (dx, dy): (f32, f32) = (delta.x.into(), delta.y.into());
                if Self::wheel_zoom(cx) || event.modifiers.control || event.modifiers.platform {
                    let at = event.position - this.view.origin;
                    let at = point(at.x.into(), at.y.into());
                    this.zoom_to(this.zoom * (dy / 400.).exp(), at, false, cx);
                } else if event.modifiers.shift && dx == 0. {
                    this.pan_by(dy, 0., cx);
                } else {
                    this.pan_by(dx, dy, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.drag = Some(event.position);
                    this.dragged = 0.;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let Some(from) = this.drag else { return };
                if event.pressed_button != Some(MouseButton::Left) {
                    this.end_drag(cx);
                    return;
                }
                let by = event.position - from;
                let (dx, dy): (f32, f32) = (by.x.into(), by.y.into());
                this.dragged += dx.abs() + dy.abs();
                this.drag = Some(event.position);
                this.pan_by(dx, dy, cx);
            }))
            // Before the cards, whose clicks stop the event.
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.end_drag(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_drag(cx)),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                // Space and Enter belong to the selected card.
                if this.dragged < CLICK_SLOP && !matches!(event, ClickEvent::Keyboard(_)) {
                    this.picked = None;
                    this.opened = None;
                    cx.notify();
                }
            }))
            .child(probe)
            .child(edges)
            .children(boxes)
            .child(layer)
            .children(menu)
            .when(ring, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(colors.border.focused),
                )
            })
            .into_any_element()
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Over a box: a button, until a press on it turns into a drag.
    fn box_cursor(&self) -> CursorStyle {
        if self.drag.is_some() && self.dragged >= CLICK_SLOP {
            CursorStyle::ClosedHand
        } else {
            CursorStyle::PointingHand
        }
    }

    /// The top left of a box and its height, in the view.
    fn frame_of(&self, p: &Placed) -> (f32, f32, f32) {
        (
            self.pan.x + p.item.x * self.zoom,
            self.pan.y + p.item.y * self.zoom + p.down,
            p.item.height * self.zoom + p.extra,
        )
    }

    fn in_view(&self, p: &Placed) -> bool {
        let (x, y, height) = self.frame_of(p);
        let (width, tall) = self.view_size();
        let wide = self.open_width();
        x + wide > 0. && x - wide < width && y + height > 0. && y < tall
    }

    /// Lines from each box to the ones that follow it, the current branch on
    /// top.
    fn edges(&self, placed: &[Placed], frame: &Frame, cx: &Context<Self>) -> AnyElement {
        let c = &cx.theme().colors;
        let port = WIDTH * self.zoom / 2.;
        let tall = self.view_size().1;
        let mut lines: Vec<(Point<f32>, Point<f32>, Hsla, bool)> = Vec::new();
        for p in placed {
            let Some(parent) = p.item.parent.map(|ix| &placed[ix]) else {
                continue;
            };
            let (from_x, from_y, height) = self.frame_of(parent);
            let (to_x, to_y, _) = self.frame_of(p);
            if to_y < 0. || from_y + height > tall {
                continue;
            }
            let on = frame.path.contains(&p.item.card);
            let color = if on {
                c.text.accent
            } else {
                c.text.placeholder
            };
            let from = point(from_x + port, from_y + height);
            lines.push((from, point(to_x + port, to_y), color, on));
        }
        lines.sort_by_key(|line| line.3);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                for (from, to, color, on) in lines {
                    let mut path = PathBuilder::stroke(px(if on { 2. } else { 1.5 }));
                    let mid = (from.y + to.y) / 2.;
                    path.move_to(at(from.x, from.y));
                    path.cubic_bezier_to(at(to.x, to.y), at(from.x, mid), at(to.x, mid));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    // ---- cards --------------------------------------------------------------

    /// Font size and line height at a scale; they stop shrinking before the
    /// text turns to dust.
    fn text_size(scale: f32) -> (Pixels, Pixels) {
        (px((13. * scale).max(10.)), px((17. * scale).max(13.)))
    }

    fn folded_run(&self, p: &Placed, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let (x, y, height) = self.frame_of(p);
        let (font, line) = Self::text_size(self.zoom);
        let card = p.item.card;
        let label: SharedString = format!("{} more", p.item.folded).into();
        div()
            .id(("history-run", card))
            .role(Role::Button)
            .aria_label(label.clone())
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(WIDTH * self.zoom))
            .h(px(height))
            .flex()
            .justify_center()
            .cursor(self.box_cursor())
            .text_size(font)
            .line_height(line)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if this.dragged < CLICK_SLOP {
                    this.unfolded.insert(card);
                    cx.notify();
                }
            }))
            .child(
                h_flex()
                    .h_full()
                    .px_2()
                    .gap_1()
                    .rounded_full()
                    .border_1()
                    .border_dashed()
                    .border_color(c.border.default)
                    .bg(c.surface.editor)
                    .hover(|s| s.bg(c.surface.elevated))
                    .text_color(c.text.muted)
                    .child(
                        Icon::new(IconName::UnfoldVertical)
                            .size(IconSize::XSmall)
                            .color(TextColor::Muted),
                    )
                    .child(label),
            )
            .into_any_element()
    }

    fn card(&self, p: &Placed, frame: &Frame, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let ix = p.item.card;
        let (x, y, height) = self.frame_of(p);
        let part = self.open_part.get(&ix).copied().unwrap_or(0.);
        let here = self.here == Some(ix);
        let on = frame.path.contains(&ix);
        // Below 100% an open card also grows sideways, from its middle.
        let width = WIDTH * self.zoom;
        let shown = width + (self.open_width() - width) * part;
        let opening = self.tweens.contains_key(&ix);
        // At 100% both texts coincide, so opening only reveals more of it.
        let fade = match (self.zoom >= self.unit, part > 0.) {
            (true, open) => f32::from(u8::from(open)),
            (false, _) => (part * 2.).min(1.),
        };
        div()
            .id(("history-card", ix))
            .role(Role::Button)
            .aria_label(name(&self.tree.cards()[ix]))
            .absolute()
            .left(px(x - (shown - width) / 2.))
            .top(px(y))
            .w(px(shown))
            .h(px(height))
            .cursor(self.box_cursor())
            .overflow_hidden()
            .rounded(radius::LG)
            .border_1()
            .border_color(if on { c.text.accent } else { c.border.default })
            .when(here, |el| el.border_2())
            .when(self.picked == Some(ix), |el| {
                el.border_2().border_color(c.text.default)
            })
            // Opaque, so no line shows through.
            .bg(c.surface.card)
            .when(part > 0., |el| el.shadow_md())
            .when(!opening, |el| el.hover(|s| s.bg(c.surface.elevated)))
            .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, _, cx| {
                cx.stop_propagation();
                this.picked = Some(ix);
                this.menu = Some((ix, *at));
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if this.dragged < CLICK_SLOP {
                    window.focus(&this.focus, cx);
                    this.toggle_card(ix, cx);
                }
            }))
            .when(here, |el| {
                el.child(div().absolute().inset_0().bg(c.ghost.selected))
            })
            .when(fade < 1., |el| {
                el.child(self.card_text(p, on, false, cx).opacity(1. - fade))
            })
            .when(opening, |el| {
                el.child(
                    self.card_text(p, on, true, cx)
                        .opacity(fade)
                        .child(self.card_foot(ix, frame, cx))
                        .child(self.measure(ix, cx)),
                )
            })
            .into_any_element()
    }

    /// The text of a closed card, or more of it at a size one can read.
    fn card_text(&self, p: &Placed, on: bool, open: bool, cx: &Context<Self>) -> gpui::Div {
        let c = &cx.theme().colors;
        let card = &self.tree.cards()[p.item.card];
        let (scale, width) = if open {
            (self.zoom.max(self.unit), self.open_width())
        } else {
            (self.zoom, WIDTH * self.zoom)
        };
        let (font, line) = Self::text_size(scale);
        let working = self.running && self.here == Some(p.item.card);
        let lines = if open {
            OPEN_LINES
        } else {
            let fit = ((p.item.height - 18.) * scale / f32::from(line)) as usize;
            fit.saturating_sub(usize::from(working)).max(1)
        };
        // Your messages stand out, as they do in the conversation.
        let (color, weight) = match (card.kind, on) {
            (CardKind::Message, true) => (c.text.default, FontWeight::MEDIUM),
            (CardKind::Message, false) => (c.text.muted, FontWeight::MEDIUM),
            _ => (c.text.muted, FontWeight::NORMAL),
        };
        let icon = match card.kind {
            CardKind::Message => IconName::User,
            CardKind::Reply => IconName::NerveMark,
            CardKind::Compaction => IconName::Layers,
        };
        let compaction = card.kind == CardKind::Compaction;
        let summary = (compaction && open && !card.brief.is_empty()).then(|| card.brief.clone());
        v_flex()
            .absolute()
            .top_0()
            .left_0()
            .w(px(width - 2.))
            .px(px(10. * scale))
            .py(px(8. * scale))
            .gap(px(4. * scale))
            .text_size(font)
            .line_height(line)
            .child(
                h_flex()
                    .flex_none()
                    .w_full()
                    .items_start()
                    .gap(px(6. * scale))
                    .child(h_flex().flex_none().h(line).map(|el| {
                        // A closed compaction has no second line to say so.
                        if working && compaction {
                            return el.child(Spinner::new());
                        }
                        el.child(
                            Icon::new(icon)
                                .size(IconSize::XSmall)
                                .color(TextColor::Muted),
                        )
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(color)
                            .font_weight(weight)
                            .text_ellipsis()
                            .line_clamp(lines)
                            .child(said(card)),
                    ),
            )
            .children(summary.map(|summary| {
                div()
                    .w_full()
                    .text_color(color)
                    .text_ellipsis()
                    .line_clamp(lines)
                    .child(summary)
            }))
            .when(working && !compaction, |el| {
                el.child(
                    h_flex()
                        .gap_1p5()
                        .child(Spinner::new())
                        .child(small("Working")),
                )
            })
    }

    /// When it was, how much work it took, and the actions.
    fn card_foot(&self, ix: usize, frame: &Frame, cx: &mut Context<Self>) -> AnyElement {
        let card = &self.tree.cards()[ix];
        let age = relative_time_label(Some(&card.created_at), RelativeStyle::Long, now_ms());
        let about = match card.tools {
            0 => age,
            tools => format!("{age} · {}", tool_calls(tools)),
        };
        let on = frame.path.contains(&ix);
        let action = |name: &'static str, icon, label: &'static str, run: Run| {
            IconButton::new((name, ix), icon, label)
                .size(ControlSize::Small)
                .disabled(frame.locked)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    run(this, ix, window, cx)
                }))
        };
        let actions = h_flex()
            .w_full()
            .gap_1()
            .child(
                Button::new(("history-go", ix), go_label(card.kind, on))
                    .size(ControlSize::Small)
                    .style(ButtonStyle::Solid)
                    .disabled(frame.locked && !on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.go(ix, cx)
                    })),
            )
            .child(div().flex_1())
            .when(self.can_continue(ix), |el| {
                el.child(action(
                    "history-continue",
                    IconName::Undo2,
                    "Continue from here",
                    Self::continue_from,
                ))
            })
            .when(card.kind == CardKind::Message, |el| {
                el.child(action(
                    "history-edit",
                    IconName::Pencil,
                    "Edit and resend",
                    Self::edit,
                ))
            })
            .child(action(
                "history-fork",
                IconName::GitFork,
                "Fork into a new conversation",
                |this, ix, _, cx| this.fork(ix, cx),
            ));
        v_flex()
            .w_full()
            .pt_1()
            .gap_1p5()
            .child(small(about))
            .child(actions)
            .into_any_element()
    }

    /// Reports how tall the open card's text is.
    fn measure(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            move |bounds, window, cx| {
                let height = f32::from(bounds.size.height) + 2.;
                window.defer(cx, move |_, cx| {
                    this.update(cx, |this, cx| {
                        if this.full.insert(ix, height) != Some(height) {
                            if this.opened == Some(ix) {
                                this.uncover(ix, cx);
                            }
                            cx.notify();
                        }
                    })
                    .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    // ---- the menu -------------------------------------------------------------

    /// The menu from the keyboard, under the card's first line.
    pub(super) fn open_menu_at(&mut self, card: usize, cx: &mut Context<Self>) {
        let at = (self.placed().iter())
            .find(|p| p.item.card == card && p.item.folded == 0)
            .map(|p| {
                let (x, y, _) = self.frame_of(p);
                self.view.origin + point(px(x + 24.), px(y + 24.))
            });
        self.picked = Some(card);
        self.menu = at.map(|at| (card, at));
        cx.notify();
    }

    fn menu_overlay(
        &self,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (card, position) = self.menu?;
        let on = frame.path.contains(&card);
        let locked = frame.locked;
        let view = cx.entity();
        let item = |label: &'static str, icon, run: Run| {
            let view = view.clone();
            MenuEntry::item(label, move |window, cx| {
                view.update(cx, |this, cx| run(this, card, window, cx));
            })
            .icon(icon)
        };
        let mut entries = Vec::new();
        if locked {
            entries.push(MenuEntry::Header(LOCKED.into()));
        }
        let kind = self.tree.cards()[card].kind;
        let copy = match kind {
            CardKind::Compaction => "Copy summary",
            CardKind::Message | CardKind::Reply => "Copy message",
        };
        let go = if on {
            IconName::MessageSquare
        } else {
            IconName::GitBranch
        };
        entries.extend([
            item(go_label(kind, on), go, |this, card, _, cx| {
                this.go(card, cx)
            })
            .shortcut("Enter")
            .disabled(locked && !on),
            if kind == CardKind::Message {
                item("Edit and resend", IconName::Pencil, Self::edit).disabled(locked)
            } else {
                item("Continue from here", IconName::Undo2, Self::continue_from)
                    .disabled(locked || !self.can_continue(card))
            },
            item(
                "Fork into a new conversation",
                IconName::GitFork,
                |this, card, _, cx| this.fork(card, cx),
            )
            .disabled(locked),
            MenuEntry::Separator,
            match self.opened == Some(card) {
                true => item("Collapse", IconName::FoldVertical, |this, card, _, cx| {
                    this.toggle_card(card, cx)
                }),
                false => item("Expand", IconName::UnfoldVertical, |this, card, _, cx| {
                    this.toggle_card(card, cx)
                }),
            }
            .shortcut("Space"),
            item(copy, IconName::Clipboard, |this, card, _, cx| {
                let text = this.tree.cards()[card].text.clone();
                cx.write_to_clipboard(ClipboardItem::new_string(text))
            }),
        ]);
        let dismiss = view.clone();
        Some(
            deferred(
                anchored()
                    .position(position)
                    .snap_to_window_with_margin(gpui::Edges::all(menu_margin(window)))
                    .child(
                        div()
                            .occlude()
                            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                                this.close_menu(window, cx)
                            }))
                            .on_mouse_down_out(
                                cx.listener(|this, _, window, cx| this.close_menu(window, cx)),
                            )
                            .child(
                                ContextMenu::new("history-menu", entries)
                                    .aria_label("Message actions")
                                    .focus_first()
                                    .on_dismiss(move |window, cx| {
                                        dismiss.update(cx, |this, cx| this.close_menu(window, cx))
                                    }),
                            ),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    // ---- the bars ---------------------------------------------------------------

    pub(super) fn retry_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("history-retry", "Retry")
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| this.retry(cx)))
    }

    /// The bars of the preview tabs, in their places.
    fn bars(&self, frame: &Frame, cx: &mut Context<Self>) -> FloatingLayer {
        let branches = self.tree.count();
        let info = match branches {
            1 => "1 branch".to_string(),
            _ => format!("{branches} branches"),
        };
        let layer = FloatingLayer::new().top_start(
            FloatingToolbar::new("history-info", "Details")
                .group(FloatingToolbarGroup::new().child(FloatingToolbarText::new(info))),
        );
        let layer = if self.conversation.read(cx).branches_failed {
            layer.bottom_start(
                FloatingNotice::new("history-failed", "The newest messages could not be loaded.")
                    .warning()
                    .action(self.retry_button(cx)),
            )
        } else if frame.locked {
            layer.bottom_start(FloatingNotice::new("history-locked", LOCKED))
        } else if branches == 1 {
            layer.bottom_start(FloatingNotice::new(
                "history-hint",
                "Edit a message or continue from an earlier one to start a branch.",
            ))
        } else {
            layer
        };
        let level = self.zoom_hovered || self.zoomed.is_some_and(|at| at.elapsed() < LEVEL);
        layer.bottom_end(
            h_flex()
                .id("history-zoom-corner")
                .items_start()
                .gap_1p5()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.zoom_hovered = *hovered;
                    cx.notify();
                }))
                .when(level, |el| el.child(self.zoom_level(cx)))
                .child(self.zoom_bar(cx)),
        )
    }

    fn zoom_level(&self, cx: &mut Context<Self>) -> FloatingToolbar {
        FloatingToolbar::new("history-zoom-level", "Zoom level").group(
            FloatingToolbarGroup::new().child(
                FloatingToolbarButton::new("history-actual-size", "Actual size")
                    .text(format!("{:.0}%", self.level() * 100.))
                    .shortcut("1")
                    .on_click(cx.listener(|this, _, _, cx| this.actual_size(cx))),
            ),
        )
    }

    fn zoom_bar(&self, cx: &mut Context<Self>) -> FloatingToolbar {
        let level = self.level();
        FloatingToolbar::new("history-zoom", "Zoom")
            .vertical()
            .group(
                FloatingToolbarGroup::new()
                    .child(
                        FloatingToolbarButton::new("history-zoom-in", "Zoom in")
                            .icon(IconName::ZoomIn)
                            .shortcut("+")
                            .disabled(level >= MAX_ZOOM)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.25, cx))),
                    )
                    .child(
                        FloatingToolbarButton::new("history-zoom-out", "Zoom out")
                            .icon(IconName::ZoomOut)
                            .shortcut("-")
                            .disabled(level <= MIN_ZOOM)
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_by(0.8, cx))),
                    ),
            )
            .group(
                FloatingToolbarGroup::new()
                    .child(
                        FloatingToolbarButton::new("history-fit", "Fit to view")
                            .icon(IconName::Scan)
                            .shortcut("0")
                            .on_click(cx.listener(|this, _, _, cx| this.fit(cx))),
                    )
                    .child(
                        FloatingToolbarButton::new(
                            "history-wheel-zoom",
                            "Mouse wheel zoom (Ctrl+wheel always zooms)",
                        )
                        .icon(IconName::Mouse)
                        .pressed(Self::wheel_zoom(cx))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_wheel_zoom(cx))),
                    ),
            )
    }
}

fn go_label(kind: CardKind, on: bool) -> &'static str {
    match (on, kind) {
        (false, _) => "Switch to this branch",
        (true, CardKind::Compaction) => "Go to compaction",
        (true, _) => "Go to message",
    }
}

/// What a closed card says. A reply can be tool calls alone.
fn said(card: &Card) -> SharedString {
    match (card.kind, card.tools) {
        (CardKind::Compaction, _) => "Context compacted".into(),
        (CardKind::Message, _) => card.brief.clone(),
        (CardKind::Reply, _) if !card.brief.is_empty() => card.brief.clone(),
        (CardKind::Reply, 0) => "No text".into(),
        (CardKind::Reply, tools) => tool_calls(tools).into(),
    }
}

fn tool_calls(count: usize) -> String {
    match count {
        1 => "1 tool call".into(),
        _ => format!("{count} tool calls"),
    }
}

/// Who wrote it and enough to name a card.
fn name(card: &Card) -> SharedString {
    let said = said(card);
    let who = match card.kind {
        CardKind::Message => "You",
        CardKind::Reply => "Nerve",
        CardKind::Compaction => return said,
    };
    format!("{who}: {}", said.lines().next().unwrap_or_default()).into()
}

fn small(text: impl Into<SharedString>) -> Label {
    Label::new(text)
        .role(TextRole::Caption)
        .color(TextColor::Muted)
}
