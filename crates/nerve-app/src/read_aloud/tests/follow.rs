use super::*;

#[test]
fn scrolls_only_when_the_point_leaves_the_band() {
    // The band of a 1000 px viewport is 200..700.
    assert_eq!(follow_distance(1000., 200.0..240.0), None);
    assert_eq!(follow_distance(1000., 660.0..700.0), None);
    assert_eq!(follow_distance(1000., 690.0..730.0), Some(490.));
    assert_eq!(follow_distance(1000., -300.0..-260.0), Some(-500.));
    // Taller than the band: its top decides.
    assert_eq!(follow_distance(1000., 250.0..1200.0), None);
    assert_eq!(follow_distance(1000., 750.0..1700.0), Some(550.));
    assert_eq!(follow_distance(0., 5.0..6.0), None);
}

#[test]
fn a_glide_covers_the_whole_distance() {
    let start = Instant::now();
    for distance in [-300., 120., 9000., -9000.] {
        let (mut total, glide) = Glide::plan(distance, 800., false, start);
        let mut glide = glide.unwrap();
        for ms in [0, 40, 140, 270, 400] {
            total += glide.step(start + Duration::from_millis(ms)).0;
        }
        assert!((total - distance).abs() < 0.01, "{distance}: {total}");
        assert!(!glide.step(start + Duration::from_millis(400)).1);
    }
    let (at_once, glide) = Glide::plan(500., 800., true, start);
    assert!(at_once == 500. && glide.is_none());
}

#[test]
fn a_page_is_read_from_its_first_visible_block() {
    let blocks = [-900.0..-500.0, -480.0..40.0, 60.0..90.0];
    assert_eq!(viewport_start_block(900., 600., &blocks), 2);
    assert_eq!(viewport_start_block(2., 600., &blocks), 0);
    assert_eq!(
        viewport_start_block(900., 600., &[-900.0..-500.0, -480.0..940.0]),
        1
    );
    assert_eq!(viewport_start_block(900., 600., &[]), 0);
}
