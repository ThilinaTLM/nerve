use super::*;

#[test]
fn tiled_sides_lose_their_margin_and_corners() {
    let floating = FrameGeometry::client(Tiling::default());
    assert_eq!(floating.inset.left, SHADOW_INSET);
    assert_eq!(floating.radius.bottom_right, CORNER_RADIUS);
    assert_eq!(floating.content_radius().top_left, CORNER_RADIUS - px(1.));

    let left_half = FrameGeometry::client(Tiling {
        top: true,
        left: true,
        bottom: true,
        right: false,
    });
    assert_eq!(left_half.inset.left, px(0.));
    assert_eq!(left_half.inset.right, SHADOW_INSET);
    assert_eq!(left_half.radius.top_right, px(0.));
    assert_eq!(left_half.content_radius().bottom_right, px(0.));

    let maximized = FrameGeometry::client(Tiling::tiled());
    assert_eq!(maximized, FrameGeometry::default());
}
