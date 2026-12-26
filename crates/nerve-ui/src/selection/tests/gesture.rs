use gpui::{point, px};

use super::*;

#[test]
fn a_press_becomes_a_drag_past_the_threshold() {
    let mut gesture = Gesture::default();
    assert_eq!(gesture.moved(point(px(10.), px(10.))), Moved::Ignored);
    gesture.press(point(px(10.), px(10.)), 1);
    assert_eq!(gesture.moved(point(px(12.), px(11.))), Moved::Ignored);
    assert_eq!(gesture.moved(point(px(16.), px(10.))), Moved::Started);
    // Back near the start: still a drag.
    assert_eq!(gesture.moved(point(px(10.), px(10.))), Moved::Dragging);
    assert_eq!(
        gesture.release(),
        Some(Released {
            dragged: true,
            clicks: 1
        })
    );
    assert_eq!(gesture.release(), None);
}

#[test]
fn a_release_without_a_drag_is_a_click() {
    let mut gesture = Gesture::default();
    gesture.press(point(px(0.), px(0.)), 1);
    gesture.moved(point(px(1.), px(1.)));
    assert_eq!(
        gesture.release(),
        Some(Released {
            dragged: false,
            clicks: 1
        })
    );
}

#[test]
fn a_double_click_drags_at_once() {
    let mut gesture = Gesture::default();
    gesture.press(point(px(0.), px(0.)), 2);
    assert_eq!(gesture.moved(point(px(0.), px(0.))), Moved::Started);
    assert_eq!(gesture.clicks(), 2);
}

#[test]
fn dragging_near_an_edge_scrolls_faster_the_closer_it_gets() {
    let (top, bottom) = (px(100.), px(500.));
    assert_eq!(edge_scroll(px(300.), top, bottom), 0.);
    assert!(edge_scroll(px(120.), top, bottom) < 0.);
    assert!(edge_scroll(px(480.), top, bottom) > 0.);
    let near = edge_scroll(px(125.), top, bottom).abs();
    let far = edge_scroll(px(100.), top, bottom).abs();
    let beyond = edge_scroll(px(20.), top, bottom).abs();
    assert!(near < far && far < beyond);
    assert_eq!(beyond, 1400.);
}
