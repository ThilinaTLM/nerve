use gpui::{bounds, point, px, size};

use super::*;

#[test]
fn distance_is_vertical_first_then_horizontal() {
    let b = bounds(point(px(10.), px(10.)), size(px(100.), px(20.)));
    assert_eq!(distance(&b, point(px(50.), px(15.))), (0., 0.));
    assert_eq!(distance(&b, point(px(0.), px(15.))), (0., 10.));
    assert_eq!(distance(&b, point(px(50.), px(40.))), (10., 0.));
    // A point beside a short piece on its own line is nearer than a piece
    // below it.
    let beside = bounds(point(px(10.), px(10.)), size(px(20.), px(20.)));
    let below = bounds(point(px(10.), px(60.)), size(px(100.), px(20.)));
    let at = point(px(90.), px(20.));
    assert!(distance(&beside, at) < distance(&below, at));
}

#[test]
fn setting_the_same_range_reports_no_change() {
    let host = Host::new();
    let range = Pos::new(0, 0, 1)..Pos::new(1, 0, 2);
    assert!(host.set_range(Some(range.clone())));
    assert!(!host.set_range(Some(range)));
    assert!(host.set_range(None));
}

#[test]
fn char_boundaries_floor() {
    assert_eq!(floor_boundary("aé", 2), 1);
    assert_eq!(floor_boundary("aé", 3), 3);
}
