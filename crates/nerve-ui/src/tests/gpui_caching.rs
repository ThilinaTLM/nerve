use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ListAlignment, ListState, ParentElement as _, Pixels, Render, Role,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, TestAppContext,
    VisualTestContext, Window, div, list, px, relative,
};

type Build = Box<dyn Fn() -> AnyElement>;

/// Counts its renders and draws whatever `build` returns.
struct Probe {
    renders: Rc<Cell<usize>>,
    build: Build,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        (self.build)()
    }
}

struct Handle {
    view: Entity<Probe>,
    renders: Rc<Cell<usize>>,
}

impl Handle {
    fn notify(&self, cx: &mut VisualTestContext) {
        self.view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    fn cached(&self, height: Pixels) -> AnyElement {
        let mut style = StyleRefinement::default();
        style.size.width = Some(relative(1.).into());
        style.size.height = Some(height.into());
        AnyView::from(self.view.clone())
            .cached(style)
            .into_any_element()
    }

    fn take(&self) -> usize {
        self.renders.replace(0)
    }
}

fn probe(cx: &mut TestAppContext, build: impl Fn() -> AnyElement + 'static) -> Rc<Handle> {
    let renders = Rc::new(Cell::new(0));
    let view = cx.new(|_| Probe {
        renders: renders.clone(),
        build: Box::new(build),
    });
    Rc::new(Handle { view, renders })
}

fn leaf(cx: &mut TestAppContext) -> Rc<Handle> {
    probe(cx, || div().size_full().into_any_element())
}

/// Opens a window on `root`, uncached, and settles the first frames.
fn open<'a>(root: &Handle, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    let view = root.view.clone();
    let (_, cx) = cx.add_window_view(move |_, _| Host(view));
    cx.run_until_parked();
    cx
}

struct Host(Entity<Probe>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

#[gpui::test]
fn cached_siblings_under_uncached_parents_are_isolated(cx: &mut TestAppContext) {
    let (a, b) = (leaf(cx), leaf(cx));
    let parent = probe(cx, {
        let (a, b) = (a.clone(), b.clone());
        move || {
            div()
                .child(a.cached(px(20.)))
                .child(b.cached(px(20.)))
                .into_any_element()
        }
    });
    let cx = open(&parent, cx);
    a.take();
    b.take();
    parent.take();

    a.notify(cx);
    assert_eq!((a.take(), b.take(), parent.take()), (1, 0, 1));
}

/// A notified view dirties its ancestors, and a cached view that misses
/// re-renders everything below it, so a cached view inside a cached view is
/// not isolated from its siblings.
#[gpui::test]
fn cached_views_nested_in_a_cached_view_all_rerender(cx: &mut TestAppContext) {
    let (a, b) = (leaf(cx), leaf(cx));
    let outer = probe(cx, {
        let (a, b) = (a.clone(), b.clone());
        move || {
            div()
                .child(a.cached(px(20.)))
                .child(b.cached(px(20.)))
                .into_any_element()
        }
    });
    let root = probe(cx, {
        let outer = outer.clone();
        move || outer.cached(px(100.))
    });
    let cx = open(&root, cx);
    a.take();
    b.take();
    outer.take();

    a.notify(cx);
    assert_eq!((a.take(), b.take(), outer.take()), (1, 1, 1));
}

/// Replaying a cached view drops its accessibility nodes, so views must not
/// be cached while accessibility is active.
#[gpui::test]
fn a_replayed_view_loses_its_accessibility_nodes(cx: &mut TestAppContext) {
    let button = probe(cx, || {
        div()
            .id("probe")
            .role(Role::Button)
            .aria_label("probe button")
            .size_full()
            .into_any_element()
    });
    let other = leaf(cx);
    let root = probe(cx, {
        let (button, other) = (button.clone(), other.clone());
        move || {
            div()
                .child(button.cached(px(20.)))
                .child(other.cached(px(20.)))
                .into_any_element()
        }
    });
    let cx = open(&root, cx);
    cx.simulate_accessibility_activation();
    button.notify(cx);
    let has_node = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            window
                .debug_a11y_tree_json()
                .is_some_and(|tree| tree.contains("probe button"))
        })
    };
    assert!(has_node(cx), "present on the frame that renders the view");

    other.notify(cx);
    assert!(!has_node(cx), "gone on the frame that replays the view");
}

/// `list` calls its item closure for visible rows on every draw, but a cached
/// row is laid out from its style and only renders when it changed or moved.
#[gpui::test]
fn cached_list_rows_render_when_changed_or_moved(cx: &mut TestAppContext) {
    let rows: Vec<_> = (0..3).map(|_| leaf(cx)).collect();
    let heights = Rc::new(Cell::new([px(20.); 3]));
    let state = ListState::new(3, ListAlignment::Top, px(0.));
    let root = probe(cx, {
        let (rows, heights) = (rows.clone(), heights.clone());
        move || {
            let (rows, heights) = (rows.clone(), heights.clone());
            list(state.clone(), move |ix, _, _| {
                rows[ix].cached(heights.get()[ix])
            })
            .size_full()
            .into_any_element()
        }
    });
    let cx = open(&root, cx);
    let take = |rows: &[Rc<Handle>]| rows.iter().map(|r| r.take()).collect::<Vec<_>>();
    take(&rows);

    rows[1].notify(cx);
    assert_eq!(take(&rows), [0, 1, 0]);

    heights.set([px(20.), px(40.), px(20.)]);
    rows[1].notify(cx);
    assert_eq!(take(&rows), [0, 1, 1], "the row below moved");
}

#[gpui::test]
fn cached_view_keeps_nodes_when_accessible_and_caches_otherwise(cx: &mut TestAppContext) {
    let button = probe(cx, || {
        div()
            .id("probe")
            .role(Role::Button)
            .aria_label("probe button")
            .size_full()
            .into_any_element()
    });
    let view = button.view.clone();
    let (host, cx) = cx.add_window_view(move |_, _| HelperHost(view));
    cx.run_until_parked();
    button.take();
    host.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(button.take(), 0, "cached");

    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        host.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        assert!(tree.is_some_and(|tree| tree.contains("probe button")));
    }
}

struct HelperHost(Entity<Probe>);

impl Render for HelperHost {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut style = StyleRefinement::default();
        style.size.width = Some(relative(1.).into());
        style.size.height = Some(px(20.).into());
        div().size_full().child(crate::components::cached_view(
            self.0.clone(),
            style,
            window,
        ))
    }
}
