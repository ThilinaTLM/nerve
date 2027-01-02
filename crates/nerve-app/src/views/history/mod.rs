//! History: a conversation's branches as a graph of cards in a centre tab.
//! One card is a message of yours, a reply or a compaction; a click opens the card with
//! its actions, a right-click offers the same as a menu. The state
//! and what the actions do are here, the moving view in `camera`, the drawing
//! in `graph` and where the cards go in `layout`.

mod camera;
mod graph;
mod layout;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Point, Render, Styled, Subscription, Task, WeakEntity, Window, div, point,
};
use nerve_ui::motion::Tween;
use nerve_ui::prelude::*;
use web_time::Instant;

use self::camera::Glide;
use self::layout::{Item, Shown};
use crate::branches::Branches;
use crate::conversation::Conversation;
use crate::hub::Hub;
use crate::local_storage::LocalStorage;
use crate::model::assign;
use crate::views::composer::{Composer, EditTarget};

/// Whether the wheel zooms without Ctrl, in every graph.
const WHEEL_ZOOM_KEY: &str = "history.wheelZoom";

/// How often a tree that lags behind a running conversation is loaded again.
const REFRESH_EVERY: Duration = Duration::from_secs(1);

pub struct HistoryPane {
    hub: Entity<Hub>,
    composer: WeakEntity<Composer>,
    conversation: Entity<Conversation>,
    tree: Rc<Branches>,
    /// The card the conversation is at, and whether the tree has its head.
    here: Option<usize>,
    current: bool,
    running: bool,
    /// The selected card.
    picked: Option<usize>,
    /// The card that shows everything.
    opened: Option<usize>,
    /// Folded runs the reader opened, by their first card.
    unfolded: HashSet<usize>,
    menu: Option<(usize, Point<Pixels>)>,

    /// How far each card is open, and the height it opens to.
    tweens: HashMap<usize, Tween>,
    open_part: HashMap<usize, f32>,
    full: HashMap<usize, f32>,

    /// The graph's top left in the view, and window pixels per layout pixel.
    pan: Point<f32>,
    zoom: f32,
    /// The zoom that shows as 100%: the interface's own scale.
    unit: f32,
    glide: Option<Glide>,
    /// The canvas on screen, and whether the graph was placed in it.
    view: Bounds<Pixels>,
    placed: bool,
    drag: Option<Point<Pixels>>,
    dragged: f32,
    zoomed: Option<Instant>,
    zoom_hovered: bool,

    focus: FocusHandle,
    refresh: Option<Task<()>>,
    _observe: Vec<Subscription>,
}

impl HistoryPane {
    pub fn new(
        hub: Entity<Hub>,
        composer: WeakEntity<Composer>,
        conversation: Entity<Conversation>,
        cx: &mut Context<Self>,
    ) -> Self {
        let transcript = conversation.read(cx).transcript.clone();
        let send_state = hub.read(cx).send_state.clone();
        let observe = vec![
            cx.observe(&conversation, |this, _, cx| {
                this.sync(cx);
                // What the locks depend on.
                cx.notify();
            }),
            // Every streamed word lands here; only the head and the run count.
            cx.observe(&transcript, |this, _, cx| {
                if this.sync(cx) {
                    cx.notify();
                }
            }),
            cx.observe(&send_state, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            hub,
            composer,
            conversation,
            tree: Rc::default(),
            here: None,
            current: false,
            running: false,
            picked: None,
            opened: None,
            unfolded: HashSet::new(),
            menu: None,
            tweens: HashMap::new(),
            open_part: HashMap::new(),
            full: HashMap::new(),
            pan: point(0., 0.),
            zoom: 1.,
            unit: 1.,
            glide: None,
            view: Bounds::default(),
            placed: false,
            drag: None,
            dragged: 0.,
            zoomed: None,
            zoom_hovered: false,
            focus: cx.focus_handle().tab_stop(true),
            refresh: None,
            _observe: observe,
        };
        this.sync(cx);
        this
    }

    /// Takes over the conversation's tree, head and run; whether any changed.
    fn sync(&mut self, cx: &mut Context<Self>) -> bool {
        let show = self
            .conversation
            .update(cx, |conversation, _| conversation.graph_at.take());
        let conversation = self.conversation.read(cx);
        let transcript = conversation.transcript.read(cx).transcript();
        let running = transcript.running();
        let head = transcript.head().map(str::to_string);
        let mut changed = assign(&mut self.running, running);
        if let Some(tree) = &conversation.branches
            && !Rc::ptr_eq(tree, &self.tree)
        {
            let tree = tree.clone();
            let anchor = self.picked.or(self.here);
            self.hold_still(anchor, |this| this.tree = tree);
            changed = true;
        }
        let current = head.as_deref().is_none_or(|head| self.tree.contains(head));
        changed |= assign(&mut self.current, current);
        let here = match &head {
            None => None,
            Some(head) if current => self.tree.card_of(head),
            // The tree is a moment behind: the branch is where it was.
            Some(_) => (self.here).or_else(|| self.tree.card_of(self.tree.last_event()?)),
        };
        changed |= assign(&mut self.here, here);
        if let Some(event) = show {
            self.picked = self.tree.card_of(&event);
            self.opened = None;
            self.placed = false;
            changed = true;
        }
        changed
    }

    /// Loads the tree again while it lacks the newest events. Only while the
    /// tab is on screen: it runs from render.
    fn keep_current(&mut self, cx: &mut Context<Self>) {
        let conversation = self.conversation.read(cx);
        if self.current
            || self.refresh.is_some()
            || !conversation.loaded
            || conversation.branches_failed
        {
            return;
        }
        self.refresh = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REFRESH_EVERY).await;
            this.update(cx, |this, cx| {
                this.refresh = None;
                if !this.current {
                    this.conversation.update(cx, |c, cx| c.load_branches(cx));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn wheel_zoom(cx: &App) -> bool {
        LocalStorage::get(cx, WHEEL_ZOOM_KEY).unwrap_or(false)
    }

    fn toggle_wheel_zoom(&mut self, cx: &mut Context<Self>) {
        let on = !Self::wheel_zoom(cx);
        LocalStorage::set(cx, WHEEL_ZOOM_KEY, &on);
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.conversation.update(cx, |c, cx| c.load_branches(cx));
    }

    fn id(&self, cx: &App) -> String {
        self.conversation.read(cx).id.clone()
    }

    fn locked(&self, cx: &App) -> bool {
        self.running
            || self
                .hub
                .read(cx)
                .rewind_locked(&self.conversation.read(cx).id, cx)
    }

    fn items(&self) -> Vec<Item> {
        layout::layout(
            &self.tree,
            &Shown {
                here: self.here,
                picked: self.picked,
                unfolded: &self.unfolded,
            },
        )
    }

    /// The cards of the current branch.
    fn on_path(&self) -> HashSet<usize> {
        self.here
            .map(|here| self.tree.path(here).into_iter().collect())
            .unwrap_or_default()
    }

    // ---- actions ------------------------------------------------------------

    /// Shows the message in the conversation, switching branch if needed.
    fn go(&mut self, card: usize, cx: &mut Context<Self>) {
        let on = self.on_path().contains(&card);
        if !on && self.locked(cx) {
            return;
        }
        let id = self.id(cx);
        let event = self.tree.text_event(card).to_string();
        let head = (!on).then(|| self.tree.leaf(card).to_string());
        (self.hub).update(cx, |hub, cx| hub.show_message(id, event, head, cx));
    }

    /// Whether anything follows that continuing here would leave behind.
    fn can_continue(&self, card: usize) -> bool {
        self.here != Some(card)
            && !self.tree.cards()[card].children.is_empty()
            && self.tree.end(card).is_some()
    }

    /// Continues the conversation after this reply.
    fn continue_from(&mut self, card: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked(cx) || !self.can_continue(card) {
            return;
        }
        let id = self.id(cx);
        let end = self.tree.end(card).map(str::to_string);
        self.hub.update(cx, |hub, cx| {
            hub.open_conversation(id.clone(), cx);
            hub.select_head(id, end, cx);
        });
        self.with_composer(window, cx, |composer, window, cx| {
            window.focus(&composer.focus_handle(cx), cx);
        });
    }

    fn edit(&mut self, card: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked(cx) {
            return;
        }
        let target = EditTarget {
            conversation_id: self.id(cx),
            event_id: self.tree.message_event(card).to_string(),
            previous_event_id: self.tree.before(card).map(str::to_string),
            text: self.tree.cards()[card].text.clone(),
        };
        let id = target.conversation_id.clone();
        (self.hub).update(cx, |hub, cx| hub.open_conversation(id, cx));
        self.with_composer(window, cx, |composer, window, cx| {
            composer.edit_message(target, window, cx);
        });
    }

    fn fork(&mut self, card: usize, cx: &mut Context<Self>) {
        if self.locked(cx) {
            return;
        }
        let id = self.id(cx);
        let event = (self.tree.end(card)).unwrap_or_else(|| self.tree.message_event(card));
        let event = event.to_string();
        self.hub.update(cx, |hub, cx| hub.fork(id, event, cx));
    }

    /// Runs `f` once the composer has followed the tab switch.
    fn with_composer(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Composer, &mut Window, &mut Context<Composer>) + 'static,
    ) {
        let composer = self.composer.clone();
        window.defer(cx, move |window, cx| {
            composer.update(cx, |c, cx| f(c, window, cx)).ok();
        });
    }

    /// Opens or closes a card.
    fn toggle_card(&mut self, card: usize, cx: &mut Context<Self>) {
        self.picked = Some(card);
        self.opened = (self.opened != Some(card)).then_some(card);
        self.uncover(card, cx);
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            // Unless the chosen item moved to the conversation.
            let id = &self.conversation.read(cx).id;
            if self.hub.read(cx).active_history(cx) == Some(id.as_str()) {
                window.focus(&self.focus, cx);
            }
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;
        if !self.focus.is_focused(window) || keys.control || keys.platform || keys.alt {
            return;
        }
        let Some(at) = self
            .picked
            .or(self.here)
            .or(self.tree.roots().last().copied())
        else {
            return;
        };
        let cards = self.tree.cards();
        let beside = |step: isize| {
            let around = self.tree.siblings(at);
            let ix = around.iter().position(|card| *card == at)?;
            around.get(ix.checked_add_signed(step)?).copied()
        };
        let to = match event.keystroke.key.as_str() {
            "up" | "down" | "left" | "right" if self.picked.is_none() => Some(at),
            "up" => cards[at].parent,
            "down" => {
                let path = self.on_path();
                let next = &cards[at].children;
                (next.iter().find(|card| path.contains(card)))
                    .or(next.last())
                    .copied()
            }
            "left" => beside(-1),
            "right" => beside(1),
            key => {
                match key {
                    "enter" => self.go(at, cx),
                    "space" => self.toggle_card(at, cx),
                    "menu" => self.open_menu_at(at, cx),
                    "f10" if keys.shift => self.open_menu_at(at, cx),
                    "escape" if self.opened.is_some() => self.opened = None,
                    "escape" if self.picked.is_some() => self.picked = None,
                    "+" | "=" => self.zoom_by(1.25, cx),
                    "-" => self.zoom_by(0.8, cx),
                    "1" => self.actual_size(cx),
                    "0" => self.fit(cx),
                    _ => return,
                }
                None
            }
        };
        if let Some(to) = to {
            // The keyboard only moves the selection; Enter goes there.
            self.picked = Some(to);
            self.opened = None;
            self.uncover(to, cx);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Focusable for HistoryPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for HistoryPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.keep_current(cx);
        let failed = self.conversation.read(cx).branches_failed;
        let loaded = self.conversation.read(cx).branches.is_some();
        if !self.tree.cards().is_empty() {
            self.step_motion(window, cx);
            return self.graph(window, cx);
        }
        let message = if failed {
            v_flex()
                .items_center()
                .gap_2()
                .child(Label::new("The branches could not be loaded.").color(TextColor::Muted))
                .child(self.retry_button(cx))
                .into_any_element()
        } else if loaded {
            Label::new("No messages yet")
                .color(TextColor::Muted)
                .into_any_element()
        } else {
            Spinner::new().size(IconSize::Large).into_any_element()
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(message)
            .into_any_element()
    }
}
