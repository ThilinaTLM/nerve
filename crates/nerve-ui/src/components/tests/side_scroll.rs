use super::*;

#[test]
fn the_offset_stays_within_the_widest_line() {
    let side = SideScroll::default();
    side.set_content_width(px(500.));
    side.0.viewport.set(px(200.));
    side.set_offset(point(px(-900.), px(0.)));
    assert_eq!(side.offset().x, px(-300.));
    side.set_offset(point(px(40.), px(0.)));
    assert_eq!(side.offset().x, px(0.));

    // A wider column shows the end of the line without a gap after it.
    side.set_offset(point(px(-300.), px(0.)));
    side.0.viewport.set(px(400.));
    assert_eq!(side.offset().x, px(-100.));
    side.0.viewport.set(px(600.));
    assert_eq!(side.offset().x, px(0.));
}
