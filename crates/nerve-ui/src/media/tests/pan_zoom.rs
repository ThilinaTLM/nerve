use super::*;

const VIEWPORT: Extent = Extent {
    width: 400.,
    height: 300.,
};

#[test]
fn fit_centres_at_the_largest_scale_inside_the_padding() {
    let content = Extent {
        width: 672.,
        height: 236.,
    };
    let t = fit(VIEWPORT, content, FIT_PADDING, MAX_SCALE);
    assert_eq!(t.scale, (400. - 64.) / 672.);
    assert_eq!(t.x, 32.);
    assert_eq!(t.y, (300. - 236. * t.scale) / 2.);
}

#[test]
fn fit_respects_the_maximum_scale() {
    let small = Extent {
        width: 10.,
        height: 10.,
    };
    assert_eq!(fit(VIEWPORT, small, FIT_PADDING, 1.).scale, 1.);
    assert_eq!(
        fit(VIEWPORT, small, FIT_PADDING, MAX_SCALE).scale,
        MAX_SCALE
    );
}

#[test]
fn zoom_keeps_the_point_under_the_pointer() {
    let start = Transform {
        scale: 1.,
        x: 10.,
        y: 20.,
    };
    let zoomed = zoom_at(start, 2., 110., 70.);
    // Content point (100, 50) stays at viewport (110, 70).
    assert_eq!(zoomed.x + 100. * zoomed.scale, 110.);
    assert_eq!(zoomed.y + 50. * zoomed.scale, 70.);
}

#[test]
fn zoom_clamps_the_scale() {
    let t = Transform::default();
    assert_eq!(zoom_at(t, 100., 0., 0.).scale, MAX_SCALE);
    assert_eq!(zoom_at(t, 0., 0., 0.).scale, MIN_SCALE);
    assert_eq!(zoom_at(t, f32::NAN, 0., 0.).scale, 1.);
}

#[test]
fn a_pan_keeps_content_in_the_viewport() {
    let viewport = Extent {
        width: 100.,
        height: 100.,
    };
    // Twice as wide as the viewport and half as high.
    let content = Extent {
        width: 200.,
        height: 50.,
    };
    let view = Transform {
        scale: 1.,
        x: -50.,
        y: 25.,
    };
    assert!(overflows(view, viewport, content));
    let to = |view, by| {
        let view = pan_within(view, by, viewport, content, 10.);
        (view.x, view.y)
    };
    assert_eq!(to(view, (-20., 5.)), (-70., 30.));
    assert_eq!(to(view, (900., 900.)), (10., 50.));
    assert_eq!(to(view, (-900., -900.)), (-110., 0.));
    // A pinch left it further out.
    let outside = Transform { x: 60., ..view };
    assert_eq!(to(outside, (5., 0.)), (60., 25.));
    assert_eq!(to(outside, (-20., 0.)), (40., 25.));
}
