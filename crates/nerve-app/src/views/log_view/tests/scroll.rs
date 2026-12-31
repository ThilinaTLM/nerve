use gpui::{
    AppContext, Context, Element, ListAlignment, ParentElement, Render, TestAppContext,
    VisualTestContext, Window, div, list, size,
};

use super::*;

const ROW: Pixels = px(20.);
const ROOM: Pixels = px(100.);
const VIEWPORT: Pixels = px(200.);

struct Rows(ListState);

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(list(self.0.clone(), |_, _, _| div().h(ROW).w_full().into_any()).size_full())
    }
}

fn draw(scroll: &LogScroll, cx: &mut VisualTestContext) {
    let rows = scroll.list.clone();
    cx.draw(point(px(0.), px(0.)), size(px(100.), VIEWPORT), |_, cx| {
        cx.new(|_| Rows(rows)).into_any_element()
    });
}

fn scroll(rows: usize) -> LogScroll {
    let list = ListState::new(rows, ListAlignment::Top, px(1000.));
    list.set_follow_mode(FollowMode::Tail);
    let scroll = LogScroll::new(list);
    scroll.settle(ROOM);
    scroll
}

#[gpui::test]
fn the_wheel_goes_past_the_end_and_back(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let scroll = scroll(20);
    draw(&scroll, cx);
    let end = scroll.offset().y;
    assert_eq!(end, px(-200.), "following rests on the last line");

    assert!(scroll.wheel(px(-60.)));
    assert_eq!(scroll.beyond(), px(60.));
    assert!(scroll.wheel(px(-60.)));
    assert_eq!(scroll.beyond(), px(100.), "no further than the room");
    assert!(!scroll.wheel(px(-60.)));
    assert_eq!(scroll.offset(), -scroll.max_offset());

    // New output is followed, and the last line stays clear.
    scroll.list.splice(20..20, 5);
    scroll.settle(ROOM);
    draw(&scroll, cx);
    assert!(scroll.list.is_following_tail());
    assert_eq!(scroll.beyond(), px(100.));

    // A step back that is longer than the room goes on into the list.
    assert!(scroll.wheel(px(130.)));
    draw(&scroll, cx);
    assert_eq!(scroll.beyond(), px(0.));
    assert_eq!(scroll.offset().y, px(-270.));
    assert!(!scroll.wheel(px(-10.)), "the list scrolls to its end first");
}

#[gpui::test]
fn few_lines_count_the_space_below_them_as_room(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let some = scroll(8);
    draw(&some, cx);
    assert_eq!(some.max_offset().y, px(60.));
    let few = scroll(3);
    draw(&few, cx);
    assert_eq!(few.max_offset().y, px(0.));
    assert!(!few.wheel(px(-20.)));
}

#[gpui::test]
fn the_scrollbar_reaches_the_room(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let scroll = scroll(20);
    draw(&scroll, cx);
    scroll.set_offset(point(px(0.), px(-50.)));
    draw(&scroll, cx);
    assert_eq!(scroll.offset().y, px(-50.));

    scroll.set_offset(point(px(0.), px(-240.)));
    scroll.settle(ROOM);
    draw(&scroll, cx);
    assert_eq!(scroll.beyond(), px(40.));
    assert_eq!(scroll.offset().y, px(-240.));

    // Dragging a selection leaves the room, but goes no further into it.
    let selecting = scroll.within_reach();
    assert_eq!(selecting.max_offset().y, px(240.));
    selecting.set_offset(point(px(0.), px(-150.)));
    scroll.settle(ROOM);
    draw(&scroll, cx);
    assert_eq!(scroll.beyond(), px(0.));
    assert_eq!(scroll.offset().y, px(-150.));
}

#[gpui::test]
fn seeking_the_start_stays_on_top_until_all_is_loaded(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let scroll = scroll(20);
    draw(&scroll, cx);
    scroll.wheel(px(-60.));

    scroll.seek_start();
    scroll.hold_start(false);
    draw(&scroll, cx);
    assert_eq!(scroll.offset().y, px(0.));
    assert!(!scroll.list.is_following_tail());

    // Earlier rows arrive above the ones on screen.
    scroll.list.splice(0..0, 10);
    scroll.hold_start(true);
    draw(&scroll, cx);
    assert_eq!(scroll.offset().y, px(0.));

    // At the start, the list keeps its place again.
    scroll.list.splice(0..0, 10);
    scroll.hold_start(true);
    draw(&scroll, cx);
    assert_eq!(scroll.offset().y, px(-200.));
}
