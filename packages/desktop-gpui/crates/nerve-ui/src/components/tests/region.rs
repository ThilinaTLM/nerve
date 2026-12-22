use gpui::{InteractiveElement as _, TestAppContext, VisualTestContext, px};

use super::*;

/// Two regions, one above the other; the first is as tall as `lines`.
struct Owner {
    lines: usize,
    renders: Vec<&'static str>,
    top: Entity<Region<Owner>>,
    top_fit: FitHeight,
    bottom_fit: FitHeight,
}

impl Owner {
    fn new(cx: &mut Context<Self>) -> Self {
        let top = Region::new(
            "top",
            |this: &mut Self, _, _| {
                this.renders.push("top");
                let height = px(10. * this.lines as f32);
                div()
                    .debug_selector(|| "top".into())
                    .w_full()
                    .h(height)
                    .into_any_element()
            },
            cx,
        );
        let bottom = Region::new(
            "bottom",
            |this: &mut Self, _, _| {
                this.renders.push("bottom");
                div()
                    .debug_selector(|| "bottom".into())
                    .w_full()
                    .h(px(5.))
                    .into_any_element()
            },
            cx,
        );
        Self {
            lines: 1,
            renders: Vec::new(),
            top_fit: FitHeight::new(&top, cx),
            top,
            bottom_fit: FitHeight::new(&bottom, cx),
        }
    }
}

impl Render for Owner {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .child(self.top_fit.element(window))
            .child(self.bottom_fit.element(window))
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Owner>, &mut VisualTestContext) {
    let (owner, cx) = cx.add_window_view(|_, cx| Owner::new(cx));
    cx.run_until_parked();
    // The first draw measures; the next one fills the cache.
    let top = owner.read_with(cx, |o, _| o.top.clone());
    top.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    take(&owner, cx);
    (owner, cx)
}

fn take(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<&'static str> {
    owner.update(cx, |o, _| std::mem::take(&mut o.renders))
}

#[gpui::test]
fn a_notified_region_leaves_its_sibling_alone(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let top = owner.read_with(cx, |o, _| o.top.clone());
    for _ in 0..3 {
        top.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let renders = take(&owner, cx);
    assert!(!renders.contains(&"bottom"), "{renders:?}");
    assert_eq!(renders.len(), 3, "{renders:?}");
}

#[gpui::test]
fn a_change_of_the_owner_fits_the_new_height(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    assert_eq!(cx.debug_bounds("bottom").map(|b| b.top()), Some(px(10.)));
    owner.update(cx, |o, cx| {
        o.lines = 3;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("top").map(|b| b.size.height), Some(px(30.)));
    assert_eq!(cx.debug_bounds("bottom").map(|b| b.top()), Some(px(30.)));
}
