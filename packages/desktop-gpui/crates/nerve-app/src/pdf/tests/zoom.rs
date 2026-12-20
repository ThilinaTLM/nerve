use super::*;

#[test]
fn zoom_renders_at_the_smallest_bucket_that_covers_it() {
    assert_eq!(BUCKETS[bucket_for(1.0)], 1.0);
    assert_eq!(BUCKETS[bucket_for(1.01)], 1.5);
    assert_eq!(BUCKETS[bucket_for(1.4)], 1.5);
    assert_eq!(BUCKETS[bucket_for(0.6)], 1.0);
    assert_eq!(BUCKETS[bucket_for(0.1)], 0.25);
    assert_eq!(BUCKETS[bucket_for(5.0)], 4.0);
}

#[test]
fn buckets_stay_within_a_zoom_step_so_zoom_reuses_bitmaps() {
    // Every zoom between two rungs maps to one bucket.
    assert_eq!(bucket_for(1.1), bucket_for(1.5));
    assert_ne!(bucket_for(1.5), bucket_for(1.6));
}

#[test]
fn render_scale_includes_the_window_scale_and_is_limited() {
    let letter = render_scale(bucket_for(1.0), 2.0, 612.0, 792.0);
    assert!((letter - 2.0 * PX_PER_POINT).abs() < 1e-4);
    // A poster at the highest bucket stays under the bitmap limits.
    let poster = render_scale(bucket_for(4.0), 2.0, 5000.0, 7000.0);
    assert!(5000.0 * poster <= 16_000.0 + 1.0 && 7000.0 * poster <= 16_000.0 + 1.0);
    assert!(5000.0 * poster * 7000.0 * poster <= 40_000_000.0 * 1.01);
}

#[test]
fn fit_modes_use_the_viewport_and_margin() {
    let page = (600.0, 800.0);
    let width = resolve(ZoomMode::FitWidth, (1000.0, 500.0), page, 20.0);
    assert!((width - 960.0 / (600.0 * PX_PER_POINT)).abs() < 1e-4);
    // A short viewport makes fit-page smaller than fit-width.
    let whole = resolve(ZoomMode::FitPage, (1000.0, 500.0), page, 20.0);
    assert!((whole - 460.0 / (800.0 * PX_PER_POINT)).abs() < 1e-4);
    assert_eq!(
        resolve(ZoomMode::Custom(9.0), (1.0, 1.0), page, 0.0),
        MAX_ZOOM
    );
    assert_eq!(
        resolve(ZoomMode::FitWidth, (0.0, 0.0), page, 20.0),
        MIN_ZOOM
    );
}

#[test]
fn zoom_steps_move_one_rung_and_stop_at_the_ends() {
    assert_eq!(step(1.0, true), 1.1);
    assert_eq!(step(1.0, false), 0.9);
    assert_eq!(step(0.93, true), 1.0);
    assert_eq!(step(MAX_ZOOM, true), MAX_ZOOM);
    assert_eq!(step(0.25, false), MIN_ZOOM);
}
